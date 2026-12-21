// Run 의 질문에 적은 답을 한 번에 보낼 글로 (화면 없이 시험한다)

const tidy = (answer: string) => answer.trim().replace(/\s*\n\s*/g, ' ')

/** 질문마다 한 줄 `Q<n>: <답>`. 비운 질문에는 `blank` 를 적어 답하지 않았다고 알린다. 적은 답이 하나도 없으면 빈 글 */
export function answerText(answers: readonly string[], blank: string): string {
  const lines = answers.map(tidy)
  return lines.some(Boolean) ? lines.map((a, i) => `Q${i + 1}: ${a || blank}`).join('\n') : ''
}

/** `from` 뒤의 첫 빈칸. 뒤에 없으면 앞에서 찾고, 다 적었으면 없다 */
export function nextBlank(answers: readonly string[], from: number): number | null {
  for (let k = 1; k <= answers.length; k++) {
    const i = (from + k) % answers.length
    if (!answers[i]!.trim()) return i
  }
  return null
}
