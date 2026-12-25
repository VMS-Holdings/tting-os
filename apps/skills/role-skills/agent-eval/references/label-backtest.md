# Backtesting LLM labels

An LLM reads each person's records from several sources together and guesses a label. Before the label is used, measure how often the guess is right on past people whose answer is known. The running example: on a serial-fiction platform, people who started author registration get the label "genre they will write", and the answer is the genre of the work they registered later. A keyword rule decides by one word, so it cannot tell a reader of a genre from a writer of it, and it cannot choose between several signals. Reading in context can, but its wrong answers look plausible too, so measure first. Only labels that pass are used to tailor copy or to split a group.

Here the comparison with the known answers does the job of the human check of `SKILL.md`. The person still decides three things: approval of the rubric, the scope to run, and storing the results. The threshold for using a label need not be set before the run; the user may set it after seeing the results (hit rate, base rate, lift). If it was given beforehand, the report shows it next to the results.

The scripts print, and the report uses, these words: `표본` (sample), `층` (stratum), `기준 시점` (cutoff), `기간` (record window), `출처` (source), `묶음 파일` (batch file), `명단` (manifest), `기준표` (rubric).

## Steps

1. Write down the question in one sentence, the label list (with fine labels if any), where the answers are, the existing rule to compare with (if any) and where the result will be used, and get the user's confirmation. Without these there is nothing to read the numbers against.
2. Draw the sample as "Sample" says and collect the records with every path of "Where the answer leaks" closed.
3. Build the batch files with `scripts/backtest_bundle.py`.
4. Fill in the rubric and show it to the user.
5. Go through "Before a bulk run", then run the judging.
6. Score with `scripts/backtest_score.py` and report.

## Where the answer leaks

| Leak | How to close it |
|---|---|
| The cutoff is set just before the answer behaviour (registering the work). Records left on the way to that behaviour inflate the hit rate | Set the cutoff at the moment the person first entered the target group. In real use the judgment also reads the present records of someone inside the group, and the number can be trusted only under the same condition |
| Records from after the cutoff come along | Per person, read only records in `[cutoff - window, cutoff)`. Cut once in the query and once when bundling |
| Data that holds the present state (profile text, subscription list) was edited after the cutoff, and the edit may contain the answer | Instead of the window, fetch the rows created before the cutoff together with their modification time, and drop the rows modified later. Report how many were dropped |
| Tags or summaries attached per person are used as material. They were made at a different time for each person, so information from after the cutoff is mixed in | Do not use them |
| Values an LLM made beforehand for each text (a summary, a classification) are used as material | Use them only under three conditions: made before the cutoff; present in the same way for the people the label will really be used on; the original text is used first where it exists. The final verdict is compared with the answer, so errors of the earlier step are caught in the hit rate |
| Columns with the answer or the existing rule get into the batch file | A batch file holds the id and the records, nothing else |
| The judging side opens the answers or earlier verdicts | Keep the answers, the manifest and earlier verdicts outside the batch folder, and say in the prompt that no other file is read |
| A label made from records of a past moment gets used as a present label | Do not store backtest results where the labels used in operation are stored |

## Sample

- Draw from the people who entered the target group and then did the answer behaviour. People without an answer are left out. In use the label also reaches people who never do it, so the `표본` line of the trust block says the numbers hold for those who did.
- If an existing rule gives a signal, draw people with the signal and people without it separately. The two strata hold different amounts of records, and their results come out separately.
- Draw about 1,000 people per stratum by a hash of the id.
- The record window is 60 days by default and never longer than the maximum the user set.
- `sample.csv` has the columns `id`, `cutoff` and `stratum`.

## Batch files

Get each source as a CSV with the columns `id`, `source` (name of the source), `ts` (time of the record) and `text`. Data that can be edited later also gets `modified_at`. Collected records and backtest results stay in local files only.

```bash
python3 scripts/backtest_bundle.py <sample.csv> <records.csv>... --out-dir <batch folder> --manifest <manifest.csv> --max-chars <N> [--days 60] [--state-source <source>]... [--cap <source>=<count>]... [--max-people 500]
```

- The script cuts each person's records again at that person's cutoff. A source named with `--state-source` is treated as present-state data: its rows created before the cutoff are kept whatever the window. A row whose `modified_at` is at or after the cutoff is dropped, for every source.
- The same text from the same person and source becomes one line with `×N`. A source given a `--cap` keeps only that many lines per person, newest first. Use it on sources with many records.
- A person with no records left is not put into a batch file: sending someone with nothing to read only costs tokens. That person stays in the manifest as `no_records` and stays in the denominator of `판정률`, unlike other unjudged cases under the counting rule of `SKILL.md`. `판정률` measures how many people of the sample can be given a label at all.
- One line of a batch file (`batch_001.jsonl` and up) is `{"id": ..., "records": {"<source>": ["<text>", ...]}}`. Other input columns are not carried over, and the script names them. People are ordered by the hash of their id.
- The manifest has the columns `id`, `stratum`, `status`, `batch` and `chars`. `status` is `sent` or `no_records`. If the manifest path lies inside the batch folder, the script stops without writing.
- The script prints the sample size, the people with records, the people per source, the total characters and the rows dropped per reason. Carry these numbers into the report.
- On a repeated id, an unreadable time, a missing column or a folder that already holds batch files, it writes nothing and exits with code 2.

Set `--max-chars` to what one judge reads in one go: a batch file has to fit into the context of one subagent. Counted in people, a batch held 100 to 150 in the stratum with many records and 500 in the stratum with few; `--max-people` sets that cap. `SKILL.md` batches by 30 to 40 cases; here people differ too much in how much they wrote, so batches are cut by characters. The limit on how many run at once, and resuming from the batches left without running a finished one again, apply unchanged.

## Rubric

Fill in the form below and keep it as one file with a version. The verdicts are spread over many batch files and have to follow the same rubric.

```markdown
# <무엇을 추측하나> 기준표 (v<n>, <날짜>, <기간>일)

대상: <어느 집단의 사람인지 한 줄>. 사람마다 최근 <기간>일의 기록(<출처 목록>)이 주어진다.
질문: <이 사람에게 어떤 라벨이 맞는가, 한 문장>

## 라벨 (이 코드 가운데서만 고른다)
<CODE(설명), CODE(설명), ...>

## 판단 규칙
1. 라벨을 직접 가리키는 근거를 찾는다. 강한 근거: <예시>
2. 방향이 반대인 신호(<읽는 쪽, 사는 쪽>)는 근거로 치지 않는다. 같은 라벨의 다른 근거가 있을 때 보조로만 쓴다.
3. 질문과 무관한 일상 기록은 무시한다.
4. 근거가 약하거나 없으면 NONE 을 낸다. 흔한 라벨이라는 이유만으로 고르지 않는다.
5. top1 은 하나다. 근거가 있는 둘째가 있으면 top2 에 적는다.
6. confidence: high(직접 근거), medium(간접 근거 여럿이 한 라벨로 모임), low(간접 근거 하나). NONE 이면 null.

## 세부 라벨 (있을 때만)
top1 안에서 근거가 한 세부 라벨을 가리키면 top1_fine, 아니면 null. 목록: <이름=CODE, ...>

## 출력 (사람마다 JSON 한 줄, 다른 말 없이)
{"id": "...", "top1": "CODE"|"NONE", "top1_fine": "FINE_CODE"|null, "top2": "CODE"|null, "confidence": "high"|"medium"|"low"|null, "evidence": "근거가 된 기록을 40자 안팎으로 인용"}
```

- Let the judge give no label when the evidence is weak. `판정률` goes down, but a label has to be trustworthy before copy is built on it.
- `NONE` is the verdict "no label". It does not become `사람 확인`, and it stays in the denominator of `판정률`.
- `confidence` says how far the label rests on evidence, and results can be cut by it later. It is a different value from the axis labels `HIGH`, `MEDIUM`, `LOW` of `SKILL.md`, which is why it is lower case.
- `evidence` quotes what a person wrote, so that the record behind a label can be checked at once. The quotes therefore stay in the verdict file and are not carried into the report.

## Judging

Start one subagent per batch file. Put the text below in its prompt and give it an output path outside the batch folder.

```text
라벨을 붙이는 일이다. 기준표 <기준표 경로> 를 읽고 그대로 따른다. 그다음 <묶음 파일 경로> 를 읽는다. 한 줄이 한 사람이고 id 와 출처별 기록이 들어 있다.
모든 사람을 기록 끝까지 읽고 직접 판정한다. 기록을 자르거나 앞부분만 읽지 않는다. 파일이 크면 나눠 읽는다.
키워드로 분류하는 스크립트를 쓰지 않는다. 코드는 파일을 나눠 읽고 출력을 쓰는 데만 쓴다.
사람마다 기준표의 출력 모양대로 JSON 한 줄을 <출력 경로> 에 쓴다.
이 두 파일 밖의 파일은 읽지 않는다. 쿼리와 네트워크 명령을 돌리지 않는다.
끝나면 출력 파일의 줄 수와 top1 별 건수만 답한다.
```

- Keep the sentence that forbids keyword scripts. The value of this method lies in reading the records and reasoning; turned into word matching, it is no different from the rule signal.
- Keep the sentence about reading to the end. With a large batch file a judge sometimes reads only the start of each person's records. If a completion report says so, run that batch file again, and only that one.
- Use a mid-size model. This rests on one comparison: on the same sample a large, a mid-size and a small model (Opus, Sonnet, Haiku) gave nearly the same verdicts; the mid-size one was cheaper than the large one and took about as long; the small one was slower and used more tokens. Compare again on a small sample when the model generation has changed, the label list is very different, or the judgment is much subtler.
- Note the tokens and the elapsed time from the completion notice of every batch file.

## Scoring

```bash
python3 scripts/backtest_score.py <manifest.csv> <answers.csv> <judged.jsonl>... [--rule rule.csv] [--labels A,B,C]
```

`answers.csv` has the columns `id` and `label`, plus `fine` when fine answers exist. A person with several answers gets several rows. `--rule` takes the labels the existing rule assigned (`id`, `label`), `--labels` the label codes of the rubric. From the verdict files the script reads `id`, `top1`, `top1_fine` and `confidence`.

| Number | How it is counted |
|---|---|
| `판정률` (labelled rate) | People given a label / the whole sample. People not sent for lack of records are in the denominator |
| `적중률` (hit rate) | People whose `top1` is one of their answers / people given a label |
| `기준선` (base rate) | Share of the sample for whom that label is an answer |
| `배수` (lift) | The label's `적중률` ÷ its `기준선` |

- People without an answer are left out, and the script reports how many. Each stratum is counted by itself, with no combined figure. Rates come with their counts and a denominator under 4 gives counts only, as `SKILL.md` says; a label given fewer than 4 times gets no `배수`.
- Within a stratum the script prints, in this order: `판정률` and `적중률`; per label the hits, `기준선` and `배수`; hits per `confidence`; hits on fine labels; the hit rate of the existing rule on the same people (the whole sample, then the people the LLM gave no label). The report keeps this order.
- Exit code 0: everything was counted. 1: a person sent for judging is missing from the output, an id is not in the manifest, or a label is outside `--labels`; the numbers are then provisional and the last line, `고칠 곳`, says why. Run the batch files with the missing people again and score again. 2: the input could not be read.
- For a batch file that was run again, pass only the new output. Two verdicts for one person are not counted; the script exits with code 2.
- Build the interpretation around three questions: whether to use each label, whether to keep the existing rule for the people who got no label, and which fine labels to merge.
- A source that holds records for only some people normally leaves many people without records. Give the people per source alongside.
- In the trust block of `SKILL.md`, the `판정` line carries the hit rate against the answers in place of the human check.
- End the report with the cost: usage per query, total judging tokens, tokens per person. Tokens per person × the real number of people lets the user choose the scope.

## Before a bulk run

A large population costs a lot of time and tokens. Before running everything, whether the backtest sample or the real population, do the pilot of `SKILL.md` (one or two batch files, measured) and show it in this table.

```markdown
| | 사람 수 | 토큰 (캐시 읽기 제외) | 토큰 (캐시 읽기 포함) | 걸린 시간 | 실측/추정 |
|---|---|---|---|---|---|
| 먼저 돌린 묶음 파일 | | | | | 실측 |
| 남은 전체 | | | | | 추정 |
```

Take a cheaper path first when there is one. A label the rule signal handles well stays with the rule. Where answer labels exist to train on, a multi-class classifier is the alternative. LLM judging is for what neither can do.

When the records are collected with queries that cost per use, keep to the following. A submitted query goes on running even after the tool call is stopped.

- Read the query file that will run, check the number of people, the period and the joins, and get a pre-run estimate (dry run) for that same file.
- Run the queries one at a time and report the usage after each. Wrapped in one loop, there is no point at which to stop.
- On a table partitioned by date, add a constant lower bound (the earliest cutoff − the window). Per-person conditions alone do not shrink the range that is read.
- Also write a test query cut down to 1% of the people. Only tables stored clustered by the person key read less for it. For a table that does not shrink, show the user the estimate and get approval, submit the query without waiting for it, check the usage every 30 seconds and cancel when it passes the cap.
- If a tool call was refused or cut off, look at the real state of the job before reporting. Cancel a job that is still running first.

## Using the labels that passed

- The cutoff is today; the flow is the same. Leave out the people the existing rule already labelled. What the LLM adds is the people the rule could not find.
- Before judging the whole population, judge a part and use that. Whether copy tailored to the label beats the default copy is not known yet. For a population that hardly changes, the rest is judged once, after the effect is confirmed.
- Split the labelled people in half: one half gets the copy tailored to the label, the other the default copy. Only a comparison inside the same label tells whether these people respond well anyway or the copy did it. The design and the verdict of that experiment belong to `metric-analysis`.
- Look at the result per `confidence` as well. If low values are dropped from the start, nobody learns whether that label is usable.
- Storing the verdicts needs the user's approval; the order of approval and execution follows `agent-contracts`. A new judgment is appended and earlier rows are not deleted. The valid row per person × question is the one whose record window ends latest; on a tie the later judging date, then the row of the later run. If one question was judged in segments, choose per person × question × segment. Keyed by person alone, the verdicts of different questions overwrite each other.
- Keep with every run: the query text that selected the people, whether it was a sample and by what rule, the rubric version, the model, and the number of people judged. An experiment assignment is not a verdict; do not store it in the same place.
- Before `evidence` goes into the store, check who can see that place.
