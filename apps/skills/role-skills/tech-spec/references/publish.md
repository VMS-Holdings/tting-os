# Publishing to a document tool

Open this to put a spec into a document tool such as a wiki or a document database, or to edit a spec that already lives in one.

## Before uploading

- Read the description and the syntax spec of the tool connected now. The same document tool can expose different tool names and support different syntax from one connection to the next, so syntax that worked before is not assumed to work here.
- Leave the characters that are syntax as they are, and escape only characters that must show literally. Escaping brackets, asterisks and block tags wholesale wipes out links, bold and other formatting. Escape nothing inside code blocks.
- Blocks whose syntax differs per tool (folds, callouts, tables) are converted to that tool's syntax.
- If the tool has a table-of-contents block, put one at the top of the document. If one is there, do not add another.
- For properties such as category or tag, choose among the existing options the one that fits the content. If none fits, do not create one: leave the property empty and tell the user. Properties the tool fills in, such as author or creation time, are not touched.
- Upload a long document section by section, within the tool's input limit.

## Editing a document that is already there

- Reread the published document just before editing it.
- Change only the sections that need changing. Unrelated content, child documents, and the existing status, properties and links stay as they are. A property changes only when the request or a confirmed fact changes it.
- Do not create a new document, and do not put the document's status back to draft.

## After uploading

- Read the published document back and compare its content and structure with the draft. Checking the syntax beforehand and checking what was actually stored are two different checks.
- Where the two differ, fix only that part and read it back again. Do not conclude that the input size is why characters came out changed.
- If it keeps failing, do not report the upload as done. Report where the local draft is and which part failed.

## Which document is the reference

- The published document is the reference and the local markdown file is a working copy, unless the user named another reference.
- When the design changes, either edit the existing document, or link a successor document and mark the existing one as superseded. What a successor must say, and what to do when you cannot edit the earlier document, is under "Save and report" in `SKILL.md`.
