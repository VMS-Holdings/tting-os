---
name: chat-resume-after-restart
description: Message sent to continue a chat answer that was cut off because the app closed or the engine stopped.
---
# Resume a cut-off answer

`{{said}}` = the messages without a complete answer yet: the one being answered when it was cut off, then anything that was waiting behind it (my follow-ups, results of delegated work). `{{wrote}}` = the `wrote` section, or empty when no text was lost.

## message
[Continue] Your last answer was cut off before it finished. Continue it from where it stopped. Do not repeat text or steps that are already done; if a step may have been cut in the middle, check its result first.

These messages do not have a complete answer yet. You may have already started on the first one.

{{said}}

{{wrote}}

## wrote
The text below is what you had written when it was cut off. I can already see it, so do not write it again or start over. Begin your reply with the words that come right after its end.

{{text}}
