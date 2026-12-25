# Check a proposal deck before it goes out

A proposal, company introduction or quote deck made for one client gets two checks before it is sent. Other clients' names are found by script. Claims without support are found by reading.

## What you need

- The file to check, as an original that can be edited: `.pptx`, HTML, a text file. The script cannot read PDF, RTF or old formats (`.doc`, `.ppt`, `.xls`, `.hwp`).
- The list of other clients' names: a text file, one name per line (a line that starts with `#` is skipped). Every name each client goes by belongs on it: formal name, short form, English name.
- Every name the receiving client goes by.
- Our own contact points that may appear in the deck (mail address, phone number).

The name list is a client roster, so it must not get out itself. Keep it in a temporary folder and use it from there; do not put it in the proposal folder or a repository. The report does not copy the list. It names only the names that were found.

No list, or the script cannot be run: write 「하지 않았다」 on the `이름 검사` line of the result, and put any name you noticed in the text you were given under 「막힘」. A check that did not run, written as a pass, makes the reader believe that no name is left, and send.

## Steps

1. Find out how the file was made. If it was copied from a deck sent to another client and then edited, first make sure that client's names are on the list. A copied introduction did have the old client's name left in it. Editing only the text visible on the slides leaves speaker notes, image descriptions and the slide master as they were.
2. Run the name check.

   ```bash
   python3 scripts/find_names.py --names <name-list.txt> --allow <receiving client's name> <file or folder>...
   ```

   Give `--allow` once for every name that may appear in this document. A listed name inside the receiving client's name (「새봄」 inside 「새봄마트」) is not flagged at that spot. Only the form exactly as written is excused, so if the document also writes 「새봄 마트」 with a space, pass that form too.
3. Read the exit value. 0: nothing found. 1: something found. 2: nothing found, but a file could not be read, or the list, a file or the usage was wrong, so the check did not happen. 2 is not a pass. When something is found the exit value is 1 even if a file was unread, so read the `읽지 못함` lines separately.
4. Decide the fix for each `걸림` line. The line gives the place and the surrounding text, with the matched characters inside `[ ]`. If you were asked to fix the file, fix it, then run again and confirm that the exit value is 0. If not, leave the file alone and write what to change.
   - A name the user confirmed may appear (a published case study): add it to `--allow`.
   - A name found inside a common word (「바른」 in 「올바른」): pass that word to `--allow`. Taking the name off the list would also miss the places where it really remains.
5. Look with your eyes at what the script cannot read. See "By eye".
6. Read the text for the rows of "Claims without support".
7. Report in the shape under "Result".

## What the script reads

| File | Read |
|---|---|
| Every file | The file name |
| Text file | Every line |
| HTML, SVG | Text, comments, attribute values such as `alt`, `title` and link addresses. In `<script>` and `<style>`: text inside quotes, comments, `url()` |
| `.pptx`, `.docx`, `.xlsx` | Slides, speaker notes, image descriptions, comments, hidden slides, slide masters and layouts, document properties, tables attached to charts, link addresses, names of files inside |

- A name in a different case, in full-width or half-width characters, or broken into fragments by a change of formatting counts as the same name. A Korean name of three or more letters is also found written with spaces or split across lines. A two-letter name is found only written together.
- An English name is matched as a whole word: `RIO` is not found in `scenario`. Its words are also found written together or joined by `-` or `_`. A Korean name is found inside a longer word too.
- A one-letter name would match everywhere, so it is skipped and reported on a `건너뛴 이름` line. Look for that name by eye.
- The name-list file itself is never checked, even when it lies inside a folder you pass.
- The `class` of HTML and one-word English setting values such as `lg` or `blank` are not read. Short English names would collide with them countless times. In HTML a name split across two paragraphs is not found.
- Slides are numbered in the order they are shown, which can differ from the number in the file name. A hit outside the slides, or in a `.docx` or `.xlsx`, is printed with its place inside the file instead of a slide number: a label and a file name (`슬라이드 마스터 slideMaster1.xml`, `문서 정보 core.xml`) for a deck's slide master, layouts and comments and for the document properties of any file, the path (`ppt/charts/chart1.xml`, `word/document.xml`) for anything else. Open the document, find the place from the surrounding text, and write that.

| Output line | Meaning |
|---|---|
| `걸림  <file>  <place>  「<name>」  …text…` | One place where a listed name was found |
| `걸린 곳 N곳, 걸린 이름 M개: …` and `파일 N개를 이름 M개로 검사했다.` | The two count lines printed after the `걸림` lines |
| `걸린 곳 없음.` | Nothing found and every file read (exit 0) |
| `읽은 파일에서는 걸린 곳이 없다. 읽지 못한 것이 있어 검사가 끝나지 않았다.` | Nothing found in the files that were read, but a file was unread (exit 2) |
| A line that ends in `검사하지 않았다.` | The list or a path was wrong and nothing was checked (exit 2) |
| `읽지 못함  …` | A file the script could not read. That file is unchecked |
| `눈으로 볼 것  …` | Pictures, video and sound it cannot read, with their number and their slides |
| `건너뛴 이름  …` | One-letter names it did not search for |

## By eye

- **Letters inside pictures.** The script cannot read a name printed in a photo, a logo, a map or a screen capture. Open, one by one, the pictures of the slides named on the `눈으로 볼 것` lines. If you cannot open them, write it under 「보지 못한 것」.
- **Cropped pictures.** A picture cropped in the presentation tool, or covered with a shape, stays whole inside the file. Once, after export to PDF, the text search of a viewer still found the words in the covered part, and the extracted picture was the whole one. Replace it with a picture that holds only the visible part. If the hidden part holds personal information or another client's name, it is 「막힘」. If you cannot see what is hidden, write it under 「보지 못한 것」.
- **Speaker notes.** Notes travel inside the `.pptx` and the recipient can read them. Exporting only the slides to PDF leaves them out, so the client is sent a PDF. If the user wants to send the original as it is, tell them the notes go with it and put it under 「확인 필요」. Another client's name or an internal figure in the notes is 「막힘」: it has to be deleted from the original before the file can go.
- **What came with the template.** Placeholder text and values that were not filled in (`{담당자 이름}`, `010-0000-0000`) and the sample company name of the template are 「막힘」. For a sample branch or department name of the template, ask under 「확인 필요」 whether the receiving client really has it.
- **People and contact points.** A mail address or a phone number that is not one of the contact points you were given is 「막힘」, and so is any value shaped like a resident registration number. If you were given no contact points, list the ones you found under 「확인 필요」 and ask.
- **HTML fragments taken from a screen.** A fragment taken from a development server once carried, as a source-location marker, a folder path of its author's computer. Text shaped like a path that is left in is 「막힘」.

## Claims without support

| Where to look | Standard | If it is not met |
|---|---|---|
| A screen called 「실제 화면」 | Only a capture of the production environment is called that. A product screen run on your own computer with sample values, a design not yet released and a redrawn screen are 「예시 화면」. A screen from code under development can differ from what was released | 「막힘」. Change it to 「예시 화면」 |
| A screen that shows production data | Not used. It holds real people and other customers' information. Fill places where a person appears with a made-up sample person | 「막힘」 |
| The caption beside a screen | It does not state a value that is not on the screen. When a screen is swapped, the caption written for the old screen stays | 「막힘」. Make the caption match the screen |
| A design not yet released | A finished design is used after the user confirms that it may be shown to the client. One in progress can change, so it is used only when the user said to use it. One put on hold is not used. If the name of the design contains a particular client, it may be a feature made for that client: ask before using it in another client's proposal | On hold: 「막힘」. The rest: 「확인 필요」 |
| Numbers | Only numbers with a basis. An estimate carries 「약」. A number that is an example or a draft says so in a footnote | Basis not found: 「확인 필요」. 「약」 or the footnote missing: 「막힘」 |
| Other clients' numbers and our internal ones | Numbers that apply to another client only, and internal matters such as cost, revenue and internal targets, are taken out | 「막힘」. Not sure whether it is internal: 「확인 필요」 |
| Customer testimonials and quotations | Only words that were really received and that we were allowed to use | 「확인 필요」 |
| A wall of client logos | This slide shows other clients on purpose. Keep only logos confirmed as usable | 「확인 필요」 |
| Access information such as a password or an account | Not included. The recipient could log in with it | 「막힘」 |

A shared proposal that several clients receive does not carry words or pictures that call a particular client to mind either. If it does: 「막힘」.

## Result

The first line is the verdict, decided by what the groups hold.

- `막힘` (blocked): 「막힘」 holds at least one item. It cannot be sent until that is removed or fixed.
- `확인 필요` (needs confirmation): 「막힘」 is empty, and 「확인 필요」 or 「보지 못한 것」 holds at least one item. It is settled when the user answers or finishes looking.
- `보내도 됨` (clear to send): all three are empty.

「예시와 초안」 (examples and drafts) and 「고친 곳」 (fixed) do not change the verdict.

```
판정: 막힘
이름 검사: 걸린 곳 1곳 (파일 2개를 이름 41개로 검사). 허용한 이름: 새봄마트

막힘
- 2번 장 발표자 노트: 「한빛물류」가 남았다. 그 문장을 지운다
- 4번 장: 내 컴퓨터에서 예시 값으로 띄운 화면을 「실제 화면」이라고 적었다. 「예시 화면」으로 바꾼다

확인 필요
- 5번 장: 「문의가 30% 줄어든다」의 근거를 찾지 못했다. 근거를 알려 주거나 뺀다

예시와 초안
- 4번 장 화면: 내 컴퓨터에서 예시 값으로 띄운 것이다
- 6번 장 일정표: 초안이다. 각주에 초안이라고 적혀 있다

보지 못한 것
- 요약.pdf: 스크립트가 읽지 못했다. 원본을 받아 다시 검사한다
- 7번 장의 그림 3개: 열어 볼 수 없었다
```

- Give places as slide numbers. Leave out a group that is empty.
- The numbers on the `이름 검사` line are copied from the two count lines of the script. For a name allowed because the user said it may appear, write who confirmed it.
- 「예시와 초안」 says where each screen came from, and which numbers and schedules are examples or drafts. Write it even when nothing is wrong: the user should send knowing what is not real.
- If you fixed something, add a 「고친 곳」 group that says what was changed into what.
- If the file was a copied and edited one, add a last line recommending that the next proposal start from a shared template with no client name in it.
- If the user wants to see the draft first with items still open, hand it over, and write 「고치기 전에는 밖으로 보내지 않는다」 under the verdict line.
- If asked to upload it, upload it so that only the recipient can see it. A proposal is client material.
