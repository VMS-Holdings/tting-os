# Collecting the spec

For spec-compare QA only: the requester handed over a design file or a planning document. The result is a numbered list of spec items. That list is the skeleton of the document; a case is the means of checking some of its items.

## 1. Read all the text in the design file

Collect annotations, developer specs, comments and explanatory text inside the screens, whatever tag they carry. Key conditions often sit in an annotation that has no tag or a different tag.

- Some tools return only a summary when they read a large screen, and the annotations drop out. Read down to the components and small frames that the annotations are attached to.
- The same component carries different annotations in each place it is used. Read the annotations in every version of the design. Before you write 「명세 없음」 (not in the spec), check whether another placement annotates the same item.
- When the design exists in several versions (draft, confirmed, latest), make a table of spec items by version and mark each item in the latest version as `남음` (still there), `빠짐` (removed) or `말 없음` (silent). If the latest version is silent and only an earlier one has the item, write that fact in the evidence of the item's verdict.

## 2. Collect the other sources

Planning documents, tickets, mockups, meeting notes. Write a link and a date for every source.

These are not specs:

- An earlier QA result, or the verification summary on a ticket. Copying a past verdict copies its mistake too.
- The PR body. It describes the implementation.

## 3. When sources disagree on one item

Follow the newer and more specific source. The usual order is: an annotation attached to the screen, then the screen drawing, then earlier mockups and planning documents. If that does not settle it, record the conflict and raise `결정 필요` (needs a decision). Do not choose by yourself. If the team has a convention, such as one tag that marks the final spec, ask first and follow it.

## 4. Number the items

S1, S2 …, one number per spec item. Verdicts and cards refer to an item by this number.
