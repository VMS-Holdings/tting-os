# What differs by kind of write

The compare target and the 「다시 보내도 되는가」 ("may it be sent again") answer that the plan lists under 「보낼 것」 come from this table: `된다` (yes) or `안 된다` (no). The sections below hold the rules specific to each kind.

| Write | Read before approval | Compare after the write | Send again after an error or no answer? | On a mismatch |
|---|---|---|---|---|
| Changing an existing target | Every current value of the target, and its modified time | The fields the request changed | `된다`. If a re-read shows it already applied, do not send | Stop and report. To roll back, restore only the changed fields to their before-values |
| Creating | Whether the same ID or name already exists; whether the targets it refers to exist | Every field in the request | `안 된다`. Search by the same ID or name first | Stop and report. Do not switch it on and do not create again |
| A create that returns the existing item for the same input | Same as creating | Same as creating | `된다` | The content may be filled in late. Read again a little later and compare; if it still differs, report |
| Switching on or off | The current state | The state read back | `된다` | Stop and report |
| Uploading a file | Whether it is already uploaded | Download what was uploaded and compare the bytes | `된다`. Skip what is already uploaded | Stop without putting the uploaded address into the request |
| Delete and recreate | The ID of the target to delete; reasons the new value could be rejected | The ID of what was deleted; the content of what was created | `안 된다` | Report at once which step it stopped at and whether the old item is already gone |
| Loading or migrating many rows | The number of existing rows; the rows that will be overwritten or deleted | Row count, duplicates, empty values | `안 된다`. Run the verification query first | Stop and report |
| Many items in one call, and sends | How many items one call takes; whether the system accepts a per-item key that prevents duplicates | The per-item results in the response | `된다` for the failed items only, with the keys used the first time. Without keys `안 된다` | Report applied and failed items separately. Items already sent are not taken back |

## Changing an existing target

- Some writes clear every field that is missing from the request (a full overwrite). Start the request from a draft that carries all the before-values and change only the fields to change. To clear a field, write an empty value instead of leaving the key out. That separates a field cleared on purpose from one that was forgotten.
- Do not keep a list of fields to carry over in a script or in instructions. Start from the shape of the target as read now. An edit meant to change only the exclusion targets of three live items once wiped their message-variable field: the stored field list did not have that field, which was added later.
- The same holds when creating by copying an existing item. Copying a fixed set of fields once produced a request without the original's variables and notes. Give the original to `scripts/guard.py changes` as `--before` and the missing fields appear in `dropped`.
- If the system offers a lock that rejects the write when the modified time sent with the request is stale, use it. On a rejection do not send again: read again and rebuild the request.
- Some writes clear the current value when a field you did not mean to change is sent as `null`. Write the current value in fields you are not changing.

## Creating

- Items are created switched off, so when a run of creations stops, what was already created stays switched off.
- When creating something users will see and a test exposure exists, show it first on the requester's screen only. List that write under 「보낼 것」 in the plan too, and call it after the compare of the created item passes. If the creation failed, do not call it.
- If the same key will be created in several environments, also read the environments you are not creating in this time. If the key is created in test and later collides in production, the code that uses the key has to change as well.
- When moving something over from another place, carry the value that decides who will see it exactly as it was, neither wider nor narrower. If the new system does not accept that value, do not send a substitute: stop and let the user choose. A wrong exposure cannot be taken back.
- Where the system checks some values barely or not at all, keep a list of what it does not check and check those yourself before approval.
- A registration that cannot be deleted, or whose key can never be used again, is attempted once, at the very end, when every value is settled. Say in the plan that it cannot be undone.
- A passing pre-check does not mean the registration went through. The pre-check looks only at rules the system does not enforce.

## Switching on or off

- Switch one item, read it back, then switch the rest together.
- If the system keeps no record of when the state changed, append one line per action to a log file once its compare is done. Do not skip work because of that log. Read the current state again.

## Delete and recreate

- Put the steps that delete nothing and the steps likely to fail first. Finish file uploads and the checks for values the system would reject before deleting.
- Report a failure with its step: delete, confirm the deletion, or create, and the ID of what was deleted. If it stopped at create after the delete, say first that the old item is already gone.
- A delete that takes no ID and removes "the current one" can remove something else. Read the target again just before deleting, and check that the deleted ID in the response is the ID you confirmed. If it differs, report at once.
- If the response says deleted and a read still shows the item, the read may be lagging. Read again a little later. If it is still there, report `어긋남` with the response and the read-back together. Do not say the delete failed.

## Loading or migrating many rows

State in the plan the method and the number of existing rows. The methods are `처음 넣기` (first load), `고쳐 넣기` (upsert), `지우고 넣기` (delete, then load) and `새 판으로 넣기` (load as a new version). If rows exist, ask the user which of the last three to use; there is no default. For a method that deletes, say that deleted rows cannot be recovered.

- The default is a dry run that writes nothing. Add the option that really writes only after the user has seen the dry-run output and approved.
- Point out four things in the dry-run output:
  - Excluded rows, grouped by reason. Load only settled values; rows holding free-text notes or empty values are not loaded. If loadable values are mixed in, fix the settings and run again.
  - The distribution of values. Everything on one value, or a value nobody expected, means the settings that read the input are wrong.
  - Values missing from the reference list. Fix a typo; leave a value that is only ahead of its deployment.
  - Rows that overwrite a value a person set with a different value. Do not pass over them: show them to the user. If there are more than expected, stop. It signals that the same target was handled twice under different criteria or that the settings are wrong.
- If a column the settings point to is missing from the header of the input file, stop. Otherwise those rows are read as empty and drop out silently.
- Make the write end in one statement, so that a failure midway changes nothing.
- Do not edit the condition that narrows a delete to this run's targets.
- When loading into several tables, load one table first and compare.
- Loading the same file twice duplicates the rows. Rename a loaded file (`.loaded`). If the load ended without an answer, do not run it again: run the verification query first.
- In an append-only table a correction is a new appended row, not a delete or an update.
- It passes with 0 duplicates and 0 empty values and, unless the method is `고쳐 넣기`, a loaded row count equal to the approved count. If there was a dry run, compare with its count too. If the source changed between approval and load and the counts differ a little, do not force them to match: report the numbers as they are.
- Write the approved counts as a JSON object and the script compares them with the result of the verification query. Write the same keys in the verification result, zeros included. Without `--exact`, 0 and a missing key count as equal, so a result with a misspelled key passes.

  ```bash
  python3 scripts/guard.py verify --exact --sent approved-counts.json --read check-result.json
  ```

## Many items in one call, and sends

- A call that ends in success still has one result per item. The whole call fails, with nothing sent, only when validation of the whole request fails. Failures after that arrive as per-item results inside a success response. Writing `반영됨` from the response code buries the failed items.
- A batch is not rolled back as a whole. When some items fail, the items already applied or sent stay.
- If the per-item results come back in the order sent, read them line against line with the list sent. Check first that the two lists have the same length.
- If the system accepts a per-item key that prevents duplicates, send it from the first attempt. On a resend pick only the failed items and use the same keys. A new key sends an item that already went out once more.
- Split the items to stay within the per-call limit. One item over and the whole call is rejected.
- When changing from batched calls to one call per item, do not let the volume and rate that go out at once exceed the original batch size.
- Do not batch sends whose order matters. Confirm with the user that the order is really needed; if it is, send each item after the result of the one before is confirmed.
