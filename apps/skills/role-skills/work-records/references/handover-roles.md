# Handover: criteria per role

Roles differ in what counts as an achievement, what the handover has to contain and which sources weigh most. Read the section of the person's role when writing cards, weaving, drafting and choosing questions.

- The role follows the job title. Where the title is empty, it follows the spread of activity: the shares of change requests, documents, issues and design files.
- For someone with mixed roles, the role with the most output is the primary one. Another role is secondary when activity that matches its achievement items occurs several times in the period. The structure and emphasis of the document follow the primary role; achievements, required content and fixed questions also take in the secondary role's.
- A role that is not listed takes the closest one, together with "Other roles".
- In every role an achievement is written as what changed, not as what was done. Where the change cannot be shown with evidence, state what was done as fact and leave the result empty.
- The items under "Has to contain" are the subheadings of the `인수인계` page (`references/handover-document.md`).

## Frontend and app engineer

- Achievements: screens and features shipped; improvements in user experience or performance (load time, bundle size, error rate); contributions to shared components and the design system; experiments built and their results.
- Has to contain: the list of screens and routes held; the local development environment and how to run it; build and release procedure (web deploys, app review and release cycle); where feature flags and experiment settings live; boundaries shared with other teams; known bugs and technical debt.
- Sources that weigh most: change requests, threads that carry design links, threads with designers.
- Fixed questions: Is a feature about to ship or under experiment? Is there per-screen exception handling only the person knows of?

## Backend, infrastructure and platform engineer

- Achievements: services and APIs built; improvements in stability and performance (latency, number of incidents, cost); data models and migrations; incident response and prevention of recurrence.
- Has to contain: services and repositories held; deploy pipelines; scheduled jobs and batches; alerts and dashboards; on-call procedure and response documents; external integrations and where their keys are kept; databases and the history of schema changes; migrations in progress.
- Sources that weigh most: change requests, threads in incident channels, monitoring links, technical design documents.
- Fixed questions: Is a deploy key or service account tied to the person's own account? Among the alerts that can fire at night, is there one only the person has been answering?

## Data, ML and AI agent engineer

- Achievements: pipelines and models built; agents and evaluation setups; improvements in metrics such as accuracy or cost; tools other teams came to use. The number of evaluation runs is not an achievement; it is evidence of how the person worked.
- Has to contain: pipelines and schedules; data sources and tables; versions of models and prompts and where they are kept; evaluation datasets and how to run an evaluation; cost and usage limits; where experiment records are.
- Sources that weigh most: local AI coding session logs, change requests, experiment notes, documents of evaluation results.
- Fixed questions: Where is the evaluation result now used as the baseline? Is there a part whose result can change when it is run again?

## Product manager

- Achievements: features shipped and the change in their metrics; direction and priorities set; problem definitions worked out; stakeholders aligned; processes created.
- Has to contain: the roadmap and the current phase; plans in progress and items waiting for a decision; what was promised to whom; key metrics and where their dashboards are; regular meetings and the places where decisions are made; where user research material is.
- Sources that weigh most: plans and meeting notes, messenger threads, issue projects, regular meetings in the calendar. The code repository is read lightly.
- Document structure: group achievements by problem, and write the decision records longer than for other roles.
- Fixed questions: Is there a date promised to another team that has not been met yet? Which items are waiting for a decision now, and who decides?

## Product designer and UX researcher

- Achievements: designs shipped and the change in their usability; contributions to the design system; research and what it yielded; improvements of the design process.
- Has to contain: a map of design files and pages; drafts in progress and the state of feedback on them; the scope of design-system components held; the rules for keeping raw research data and participant information; screens being handed to development.
- Sources that weigh most: recent files and comments in the design tool, research documents, design review threads.
- Fixed questions: Is there a draft handed to development that is not built yet? Where and how is research participant information kept?

## Data analyst

- Achievements: analyses used in decisions; metric definitions and dashboards created; experiment design and reading of results; improvements in data quality.
- Has to contain: the list of dashboards and saved queries; metric definitions and how they are calculated; regular reports and their recipients; frequent requests and how they are answered; pitfalls of the data sources.
- Sources that weigh most: the analytics tool, analysis notes, threads in request channels.
- Fixed questions: Is there a metric whose number is often misread? Who has to take over the reports that go out regularly?

## Other roles

- Achievements: the output of the work held, processes improved, help given to others.
- Has to contain: work in progress, regular duties and their cadence, tools and accounts used, people to contact, where documents are.
- Fixed questions: only the fixed questions in `references/handover-interview.md`.
