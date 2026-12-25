# A number as a sentence, a table or a chart

First write in one sentence the judgment the reader makes with this number. If the sentence alone carries it, stop there. A table is for looking up exact values by the same criterion. A chart is for a trend or a distribution that only shows when many values are compared by eye. Having many numbers is not a reason for a chart.

## Pick by the reader's question

| The reader asks | Show it as | Where not to use it, and what to hold to |
|---|---|---|
| How far apart are two values | One pair: a sentence. A table when exact values, policy conditions, several units, or effect and risk have to be found side by side | Metrics measured on different bases are not put in one chart; they stay a sentence or a small table |
| Which group is larger | Bars (2 to 12 rows): groups with the same unit, or the shares of people who meet overlapping criteria, such as 「1번 이상 주문」 and 「3번 이상 주문」 | Overlapping criteria are not stacked. Values with different units do not share an axis. Quantiles are not stacked and medians per segment are not added. A ratio names its denominator |
| Since when did it change | A line, for three or more ordered points in time | A missing day is not filled with 0; mark the stretch with no observation. Uneven date gaps are drawn at their real distance. Only values with the same unit and the same time basis are joined. With negative values, different denominators or blanks mixed in, split the chart or use a table. Dates, versions, policy thresholds or example headcounts alone do not make a trend |
| How is one whole divided | A pie to compare 2 to 4 large parts; a donut (2 to 6 parts) to stress the share of one item | Only when the source confirms raw counts that do not overlap, leave nothing out, and add up to the whole. Ratios that add up to 100 are not proof of a composition. Answers where several options could be picked, a top-N ranking, ratios of different things and percentiles stay bars. Do not create a 「나머지」 (rest) the raw data does not have. Do not change raw values to make rounded values add up |
| How does the make-up differ between groups | Stacked bars. Stacked to 100% when groups of different size are compared by share | Stack only 2 to 4 part values of the same unit that can be added. Compare the sum of the parts with the total the source counted separately. Averages, overlapping criteria, answers where several options could be picked, values that were not aggregated and percentiles are not stacked. When the same person is in several stages, such as sign-up, first payment and repeat payment, do not stack |
| At which step do the same people drop out | A funnel (2 to 12 steps) | Only when the same group was followed in order and the headcount never grows. Every ratio is against the first step. With branches, re-entry or repeat visits, split the path or use plain bars. A flow that counts the same people again at each step is not cut into a pie |
| Which group moved where, and how many | A flow diagram (Sankey: line width is quantity) | Only when origin and destination were both observed for each stretch. With only the number left at each step it is a funnel |
| Two ratios with different denominators have to be seen together | Each ratio shown apart with its base: 「검색한 4,000명 가운데 예약한 사람 15%」, 「예약한 600명 가운데 취소한 사람 4%」 | Not joined by a line and not put on one axis that compares heights. Sample size or numerator count is written only when the source has it |
| How does the count of the same population change when the criterion changes | Bars or a comparison table | The values overlap, so they are not merged into a pie. They are not joined by a line as if time passed |
| Which option to choose | A table that holds only condition, cost and verdict | The verdict (`추천`, `보류`, `비추천`) gets a short column of its own and the reason stays in the same row. The choice is readable with color turned off. A long comparison is split by who decides or by execution step |
| Where does it branch and merge, in which order | A flowchart | Even when steps carry numbers, if the main question is order or branching, do not turn it into a chart: attach the values to the path. Cases without a causal relation are not joined by arrows. No arrows between independent options or work done in parallel |

## Align before drawing

- Check that the two sides compared share the aggregation period, the event counted, the population, the definition of the denominator and the unit. Actual observations and targets are not mixed into one series.
- Ratios aggregated under the same conditions can be compared across groups of different size when each group's denominator is stated. Ratios that answer different questions are kept apart so that they are not read as a difference or a change.
- Medians aggregated separately are not added or divided.
- One end of a range, or a rough ratio, is not turned into an exact sample size.
- When the source has only a graph, compare the aggregate values, period, unit, legend and exceptions written on the picture. Do not recover precise values by measuring bar heights or axis ticks. When only some values can be confirmed, compare only those and state the limit.
- An observed comparison does not establish a cause.
- A caution band or a reference line is drawn only when a criterion was agreed beforehand, and the body states that criterion. Do not create one.

## What sentence, table and figure each do

- One chart, one unit. Table and figure answer different questions. The same answer is not repeated as sentence, table and chart.
- Numbers that are in a table are not listed again in a sentence. The sentence says what the figures mean and under which condition the judgment changes. After a figure, write how to read the difference and how far a decision can go on this data.
- Values written along the dates, as in 「월요일 212건, 화요일 230건, 수요일 241건」, make the reader compute the trend. Write the observation and its limit as a sentence and show the trend as a figure.
- A long time series is split into comparison periods that mean something, and every row can be found in the raw data of the appendix.
- Each figure has one line with period, population and aggregation basis. A stretch that was not measured is named there.
- Check separately that the sentences make sense with tables and figures removed, and that a figure with its caption shows the difference with the sentences covered.
- When a figure and a sentence disagree on a number, compare population and period in the source first.

## Bar length and marking up and down

- When the same ratio is shown in several figures, 100% is the full length in all of them. Do not use an upper bound that cuts off a measured value.
- When marking better and worse, flip the direction for metrics that are good when they fall: errors, failures, delay, cost. When metrics with different directions share a table, such as subscribers and payment failure rate, decide per row.
- When the direction is not clear, mark it neutral. It is also neutral when the confidence interval of the difference includes 0. The sign alone does not make a difference statistically meaningful, and does not make it a cause.
- The sign and the unit stay, so that the change can be read with the marking turned off.
