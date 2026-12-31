use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    ai::{
        agents::{Agent, AgentReply},
        prompt,
        tools::{WorkoutJob, WorkoutTools},
    },
    models::workouts::{self, Status},
    views,
};

/// Has the trainer plan or review one workout, then updates the open pages.
///
/// The broadcast only reaches browsers when the worker runs in the server
/// process (`cargo loco start --server-and-worker`).
pub struct Worker {
    pub ctx: AppContext,
}

#[derive(Deserialize, Debug, Serialize)]
pub struct WorkerArgs {
    pub workout_id: i64,
    pub job: WorkoutJob,
}

#[async_trait]
impl BackgroundWorker<WorkerArgs> for Worker {
    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }

    fn class_name() -> String {
        "WorkoutCoach".to_string()
    }

    /// An agent failure is recorded on the workout and returns `Ok`: the page
    /// offers a retry, so the queue must not retry as well.
    async fn perform(&self, args: WorkerArgs) -> Result<()> {
        let db = &self.ctx.db;
        let workout = workouts::Model::find_by_id(db, args.workout_id).await?;
        let outcome = self.run_trainer(&workout, args.job).await;

        // The saved row decides whether the job worked: the agent may save and
        // then fail to reply, or reply without having saved anything.
        let workout = workouts::Model::find_by_id(db, args.workout_id).await?;
        let (running, done) = match args.job {
            WorkoutJob::Generate => (Status::Generating, Status::Ready),
            WorkoutJob::Review => (Status::Reviewing, Status::Reviewed),
        };
        let status = workout.status();
        let workout = if status == running {
            match outcome {
                Ok(_) => tracing::error!(?args, "agent finished without saving"),
                Err(err) => tracing::error!(?args, error = %err, "agent failed"),
            }
            let workout = workout.into_active_model();
            match args.job {
                WorkoutJob::Generate => workout.fail_generation(db).await?,
                WorkoutJob::Review => workout.fail_review(db).await?,
            }
        } else {
            if let (true, Err(err)) = (status == done, outcome) {
                tracing::warn!(?args, error = %err, "agent failed after saving");
            }
            workout
        };

        views::workouts::broadcast(&self.ctx, &workout)
    }
}

impl Worker {
    async fn run_trainer(&self, workout: &workouts::Model, job: WorkoutJob) -> Result<AgentReply> {
        let prompt = match job {
            WorkoutJob::Generate => prompt::workout_generation(workout.scheduled_on),
            WorkoutJob::Review => {
                let (Some(plan), Some(report)) = (workout.plan(), workout.report()) else {
                    return Err(Error::string("workout has no report to review"));
                };
                prompt::workout_review(workout.scheduled_on, &plan, &report)
            }
        };
        let tools = WorkoutTools {
            workout_id: workout.id,
            job,
        };
        Agent::Trainer.run(&self.ctx, &prompt, Some(&tools)).await
    }
}
