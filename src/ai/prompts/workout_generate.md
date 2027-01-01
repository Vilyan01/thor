Build the operator's workout for {date} ({weekday}).

1. Call `list_recent_workouts` to see what was planned and what the operator actually did.
2. Decide today's session from that history, the check-ins and the shared memory. Start small and progress gradually.
3. Call `save_workout_plan`. If it answers with errors, fix them and call it again until it answers {"ok":true}.
4. Then reply with one short sentence, plus REMEMBER lines if there is something new worth recording.
