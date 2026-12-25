# Peer feedback: choosing and reading conversations

For reading through connected tools. When the user pastes the records, only "Conversations left out" and "Collection status" apply.

## Fix the candidates first, open only those

- Collect in one pass. With several colleagues, do not repeat the searching and reading once per person: build one candidate list, read it, then divide the results by colleague. Repeating it per colleague once ran into the usage limit. One colleague's material is not mixed into another's.
- Candidates are made from search results alone. Do not open conversations in order to screen them.
- Search first, month by month, only for posts in which the two mention each other. Once a colleague has 10 or more candidates, stop there. In one run, 18 mention searches gave 138 candidates, and some 70 channel lookups done before them were never used.
- Widen the search only below 10. In the channels that came up in those results and in the channels the user named, find the colleague's posts and add the conversations in which a post by the user appears as well. If that is still not enough, look for channels both are in. Stop at 10.
- A candidate is a conversation in which posts by both appear, or in which one mentions the other. A conversation with only the colleague's posts and no mention of the user lies outside the overlap and is not opened. A conversation that turns out, once opened, to hold no post written by the colleague, only their name, is dropped from the material.
- Code reviews: only reviews of each other's changes, searched in both directions. A review search with 0 results cannot tell "no reviews" from "wrong account name", so check first that the colleague's account exists.
- Issues, experiments and documents: only those the two held together or edited together. A wide search by assignee drags in work the colleague did alone. Where the tool cannot tell which documents both edited, take only the documents the user names as shared work.

## Check that the search condition took effect

In some environments the condition "posts that mention the other person" is ignored and all posts of one person come back. Check the first page for each direction.

1. Count the posts on the first page that carry a mention of the other person. Half or more is normal. A few other replies from the same conversation are always mixed in.
2. Below half, the condition was ignored. Do not page further through the same search in that direction; keep only the posts that carry a mention.
3. Search again by name. From a name search, only posts in which the name addresses or refers to the other person become candidates. If the name is also a common word, or someone else has the same name, keep only posts that carry a mention.
4. Write into the collection status: 「이름 검색 기준(이름을 부르지 않은 대화는 빠질 수 있음)」 ("by name search; conversations that do not use the name can be missing").

## How many to read

- With 30 candidates or fewer for a colleague, read them all. Above that, read 30 and keep the count and links of the rest.
- When several colleagues bring the total above 90, ask before reading: 「대상 N명이라 대화 M개를 읽게 돼요. 그대로 읽을까요, 한 명당 개수를 줄일까요?」
- The expected volume on the start screen is given by the total of conversations to read: `적음` (small) for 30 or fewer, `보통` (medium) for 31 to 90, `많음` (large) above 90. A conversation with more than 100 replies counts as three. Reading 8 conversations that included 3 long ones cost more than twice the estimate made at about 18,000 tokens per conversation.
- Where subagents are not available, cut to 10 per colleague. Give 1 to every month that has conversations first. Inside a month, choose in this order: conversations in which posts by both were found, conversations in which the user mentions the colleague, conversations found only through the colleague's mention of the user. When conversations that merely carried the name came first, 4 of 13 opened had no post by the user.
- Reading fewer does not lower the thresholds for a card. If few cards result, ask once: 「읽은 대화가 적어서 카드가 적을 수 있어요. 더 읽어 볼까요?」

## Spread the reading over the months

Choosing by number of replies alone piles the reading into the month with the most collaboration and leaves the other months thin.

1. Count the shared conversations per month and give every month 5 first, or all of them where a month has fewer than 5.
2. Fill the rest by number of replies and number of posts by the colleague. Inside a month, choose first the conversations in which the colleague's posts are long and replies are many, and those that hold a deliverable, a decision or coordination by the user.
3. Make a table per month of shared conversations against conversations to read. If the user fixed the number to read, only redistribute the monthly shares inside it. At the default cap, when some month would be read less than half, tell the user in one message how many more would be read and the expected volume, and let them decide. With 10 or fewer more to read, read them without asking and note it in the collection status.

Do not read from the first date onward and stop at the cap. Distribute over the whole period first, then apply the cap.

## Long conversations

- Of a conversation with more than 100 replies, read only the pages around the colleague's posts, 3 pages per conversation at most, and mark it `일부만 읽음` ("read in part"). The paragraph on how the work of that topic was divided is written only from the part that was read.
- Work is divided among subagents by channel. Divided by colleague, the same conversation is read several times. The results come back split by colleague.
- A long conversation gets one subagent for that conversation alone, which records the colleague's posts page by page as it reads. One agent given several long conversations recorded 16 of about 100 posts by the colleague.

## Conversations left out

- A conversation whose subject is a particular individual's hiring, transfer, terms of employment, review, discipline or dispute is left out. Judge by the content of the conversation, not by the channel name: a team whose work is reviews or hiring has such words in the names of its work channels. Conversations that discuss the system and its procedures are read.
- The number of conversations left out goes into the collection status.

## Collection status

- For each place read, one state: `전체` (all), `부분` (part), `연결 안 됨` (not connected), `고르지 않음` (not chosen).
- Per colleague 「함께한 대화 N곳 가운데 M곳 읽음」 (M of N shared conversations read), and per month the shared count against the read count. When N is a number found by search, do not call it `전체`.
- How the candidates were made and what that method misses, for example 「서로 부른 대화 기준(부르지 않고 같은 대화에서 이야기한 경우는 빠질 수 있음)」 ("by mutual mentions; talk in the same conversation without a mention can be missing").
- The number of conversations left out as sensitive, and the fact that private chats were not read.
- No sentence that reads as if a whole stretch of the period were missing, such as 「○월 이후는 찾지 못함」. Show with numbers which months are thin.
- A place that is blocked is noted as `연결 안 됨` or 「권한 필요」 ("permission needed") and reported together with the summary when that is shown for confirmation.
