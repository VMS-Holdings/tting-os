// 첫 실행 튜토리얼 칸. → · Enter 다음, ← 이전, Esc 건너뛰기
import { TourCard } from '@tting-task-manager/ui'
import * as React from 'react'
import { useT } from '../i18n'
import { endTutorial, loadTutorial, locateInFrames, showStep, TOUR_STEPS, useTourStep } from './tour'

export function Tutorial() {
  const t = useT()
  const step = useTourStep()
  React.useEffect(() => {
    void loadTutorial()
  }, [])

  React.useEffect(() => {
    if (step === null) return
    const last = step === TOUR_STEPS.length - 1
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'ArrowRight' || e.key === 'Enter') {
        if (last) endTutorial()
        else showStep(step + 1)
      } else if (e.key === 'ArrowLeft') {
        if (step > 0) showStep(step - 1)
      } else if (e.key === 'Escape') endTutorial()
      else return
      e.preventDefault()
      e.stopPropagation()
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [step])

  if (step === null) return null
  const s = TOUR_STEPS[step]!
  const last = step === TOUR_STEPS.length - 1
  return (
    <TourCard
      target={s.target}
      title={t(s.title)}
      body={t(s.body)}
      progress={t('shell.tour_progress', { n: step + 1, total: TOUR_STEPS.length })}
      nextLabel={t(last ? 'shell.tour_done' : 'shell.tour_next')}
      backLabel={t('shell.tour_back')}
      skipLabel={t('shell.tour_skip')}
      onNext={() => (last ? endTutorial() : showStep(step + 1))}
      onBack={step > 0 ? () => showStep(step - 1) : undefined}
      onSkip={endTutorial}
      locate={locateInFrames}
    />
  )
}
