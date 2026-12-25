# When driving the screen gets stuck

Pitfalls that the tools' own help does not mention.

## Opening a screen

- If a deep link exists, open the screen under test with it.
- A screen that checks where the user came from can behave differently when it is opened by link. Ask the screen's owner whether it needs a test parameter.

## Taps and swipes

- A tool that taps by coordinate takes points, not pixels. Divide the pixel position in the screenshot by the screen scale.
- A swipe that starts on a floating element (a card, a button) is taken by that element, and the page does not scroll. Start on an empty area.
- A swipe faster than 0.15 seconds can be ignored. Use 0.3 to 0.5 seconds.
- If the page still does not scroll, change the `scrollTop` of the scrolling element a little at a time from the webview console, so that scroll events fire.
- Text-input tools cannot type Korean into an iOS simulator. Set the simulator keyboard to the Korean 2-set layout (「두벌식」) and send Latin keys; the jamo combine. Sending `xptmxm` types 「테스트」.

## Captures and recordings

- A simulator writes a frame only when the screen changes. Fix the fps when you convert to GIF.
- Make the GIF about 360px wide at about 15 fps, and hold the last frame for one second.

## State inside a webview

Attach webview debugging and use the console to clear stored records, to fail one chosen request, or to intercept the event logs sent to the app.

- Reopening the screen changes the debugging target. If webviews pile up, restart the app to clear them and find the target again.
- On iOS WKWebView, overwriting a function on `window.webkit.messageHandlers.<name>` to catch calls to the app may not take effect. Wrap the function on the prototype instead (`Object.getPrototypeOf(handler).postMessage`).
- A patch is gone when the page reloads. To catch the log of the first impression, use a script that applies the patch again and again from the moment the page exists.
- Some requests do not show up in Resource Timing. Wrap XHR and fetch and record the URL, the status and the start of the response; you then see at once whether the server returned an empty value.
- Remove your patches when you finish.

## Push notifications

- Recent iOS simulators receive remote push. On the lock screen, tapping a stack of notifications expands it, and tapping one notification navigates.
- For the server's send record, ask its owner to look it up for the same time.
