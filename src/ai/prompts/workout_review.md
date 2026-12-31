The operator finished the workout for {date} ({weekday}) and reported the results.

Plan:
{plan}

Report. `sets` lists, per exercise in plan order, the amount done in each set in that exercise's unit:
{report}

1. Call `list_recent_workouts` if you need earlier sessions to judge progress.
2. Call `save_workout_review` with your feedback. If it answers with errors, fix them and call it again until it answers {"ok":true}.
3. Then reply with one short sentence, plus REMEMBER lines for what future planning needs: estimated one-rep maxes, loads that were too easy or too hard, pain, or a note for Loki.
