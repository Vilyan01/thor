# Thor & Loki

Named after my cats, Thor and Loki, because they are adorable and I love them.

I am incredibly out of shape, and it's not getting any better. I lack a lot of self dicipline and need to be told what to do. That's where you come in!

## Objective

I am looking to get in shape in 180 days. The only way to do that is through diet and exercise, I am fully aware of that, however unless someone hands me a schedule I won't be doing that. But luckily there is AI to generate schedules and stuff now! I'd like for you to become that tool through agentic workflows.

I will be operating this mostly from my iPad. Workout and nutrition is decided by a set of AI agents that are specifically setup to serve my needs.

## Agents

There are two primary agents involved here, and they should work together and talk to one another to develop a plan for me. There is a nutritionist and a personal trainer.

### Personal Trainer (Thor)

The personal trainer's objective is to come up with my weekly and daily workout routine, depending on how I am feeling that week but it should push me to better myself. I'm pretty out of shape, so starting small and working my way up over a few weeks should be able to be doable through a mixture of cardio and strength training. The primary objective is burning fat, but I would also like a better physique as well.

As far as eqipment, I have my own feet for walking, running, etc. I have a rowing machine, an F22 power bench with olympic bar and and the wavy curling bar, and a set of dumbell weights. The agent should start by helping establish what I am capable of with one-rep max over time, and use that information to develop my profile. Each workout will be reported and there will be a weekly checkin to check my progress and all that context should go into my future tools.

Rest is important, too. That needs to be taken into account with everything.

### Nutritionist

I'm pretty lazy when it comes to cooking, but I'd make an exception for weekly or twice a week prep sessions. This will be a good way to save money, too. The nutritionist is responsible for scheduleing breakfast, lunch, and dinner and generating a shopping list for me to support it every week or twice a week depending on what it is and the energy level. Again, the goal is burning fat while supporting strength gain and physique.

## Communication

It is important that there is a shared memory between the two agents, this can be a postgres table where the agents can record important things and communicate with one another.

## Delivery

Like I mentioned, this will be from my iPad use mostly when I am working out to record workout sessions.

## Time off

I go on vacation, so sometimes I need to just "turn it off for a few days", having the ability to schedule vacations will be necessary.
