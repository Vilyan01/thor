use loco_rs::prelude::*;

use crate::models::{_entities::users, users::RegisterParams};

/// Creates the operator's account on a fresh database. Safe to run on every
/// deploy: once an account exists it changes nothing.
pub struct UserBootstrap;
#[async_trait]
impl Task for UserBootstrap {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "user:bootstrap".to_string(),
            detail: "Create the account unless one already exists. Sends no mail.\nUsage:\ncargo loco task user:bootstrap email:user@example.com name:\"John Doe\" password:\"securepassword\"".to_string(),
        }
    }
    async fn run(&self, app_context: &AppContext, vars: &task::Vars) -> Result<()> {
        let params = RegisterParams {
            email: required(vars, "email")?,
            password: required(vars, "password")?,
            name: required(vars, "name")?,
        };

        match users::Model::create_with_password(&app_context.db, &params).await {
            Ok(user) => {
                // The operator set this address in the deployment: no verification mail.
                let user = user.into_active_model().verified(&app_context.db).await?;
                println!("Account created for {}", user.email);
            }
            Err(ModelError::EntityAlreadyExists) => {
                println!("An account already exists. Nothing to do.");
            }
            Err(err) => return Err(err.into()),
        }
        Ok(())
    }
}

fn required(vars: &task::Vars, key: &str) -> Result<String> {
    vars.cli_arg(key)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| Error::string(&format!("{key} is mandatory")))
}
