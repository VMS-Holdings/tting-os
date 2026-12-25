# Reading 2: where what is written disagrees with itself

Put side by side, the two quotations of a finding have to show the mismatch with no explanation. Arithmetic on their own figures does not count as explanation: do it and write the result. Drop a finding that needs a guess about anything the document does not say.

## The seven checks

1. `fact_conflict` The same fact appears in two places with different values or in different words.
   - Compare summary with detail, title with body, table with prose, and struck-through sentences with live ones.
   - When a summary sentence lifts a number from the detail, see whether the name of the metric changed on the way (cumulative app installs in the detail, called monthly users in the summary).
   - Look for two rules or conditions that cannot both hold when applied together. But when one side is a paid product or a benefit of a higher tier, do not call it a contradiction: the mismatch may be what the product sells (an exemption from the general rule). Flag instead that the document does not say how the two rules fit together (a "two-device limit" and a higher plan's "unlimited viewing": no word on whether the plan lifts the device limit or only raises picture quality).
2. `incomparable_values` Values on different bases stand side by side and read as a comparison.
   - Different period lengths (three months against twelve months, compared as a multiple).
   - Different denominators (retail investors' trading value against total trading value).
   - Different definitions or units (transaction volume against revenue).
   - Different sources (a figure quoted from an article against one the author counted). Ask whether the author confirmed that the denominators match.
   - Values for the same thing differ widely by source and are only set side by side, with no decision on which one to use (a user count the company announced and an outside research firm's estimate, three times apart). When other comparisons in the document use one of the bases, the comparison holds only after everything is put on that basis.
3. `unclear_basis` The basis of a value is not written.
   - The two terms of a comparison are not identified (a notation like 「2023년 3월기 대비 2.7배」, "2.7 times the fiscal year ended March 2023").
   - The denominator of a share (%) is unknown. Percentages of nested items mix "of the level above" with "of the total".
   - A growth rate comes with no absolute size. See whether growth of a total is used as evidence of growth after the base itself was enlarged (more stores, for example).
   - An image or screenshot used as evidence has no source. This does not apply to a document that says the author tested the thing directly.
4. `label_mismatch` A name and its content disagree.
   - The subject in an item's heading differs from the subject of the proper nouns in its body (the name of bookstore B's payment service under bookstore A's item).
   - The attribute a category label states (B2B or B2C, recurring or per-transaction payment) disagrees with the content.
   - When the key word of a section comes back in individual cases, see whether the same word means the same behavior (the section's 「구독」 is a recurring payment, while 「구독」 in a case means following for updates).
5. `source_mismatch` A source link does not fit the content.
   - A link that starts with `file:///` opens only on the author's computer. Layer: `[채워야 할 것]`.
   - A scheme other than http or https (an app-only link, for example) needs a check that it opens. Layer: `[다듬을 것]`.
   - The domain cannot be a basis for that claim. The link carries ad parameters (`utm`, `gclid`). The same link is used again for another item. A date in the URL is earlier than the time the claim is about.
6. `unexplained_action` Under the conditions as written, there is no reason to take the action.
   - Look for places where two sentences put together leave the action without a reason (the fee is the same, yet a switch is forced; the document wants to win someone over, yet offers no incentive to move).
   - See whether the billing method points the same way as the exposure or allocation logic (money is made only when items sell, yet items that do not sell are shown first).
   - See whether a reward is certain or a matter of chance. If chance, see whether its expected value is enough to cause the action.
7. `retracted_policy` Something was withdrawn, reversed or stopped, and no reason is given.
   - When a policy reversed within a year, or a feature dropped after launch, appears only as one cell of a timeline with no word on why it was dropped, flag it as something to dig into. Such a reversal is a candidate for the conclusion.
