// 할 일 작업대: 왼쪽 할 일 대화, 오른쪽 패인. 처음에는 Run 목록이고, Run · 결과물을 열어 나란히 본다
import { Button, closePane, hasPane, isLeaf, type PaneControl, paneDragProps, PaneGrid, PaneHead, paneLeaf, paneLeaves, type PaneNode, type PaneSide, replacePane, ResizeHandle, SkeletonList, Split, SplitPanel } from '@tting-task-manager/ui'
import { ArrowLeft, FileStack, List, Play } from 'lucide-react'
import * as React from 'react'
import type { LiveKind, Preview, Run } from '../../api-types'
import { useT } from '../../i18n'
import { OutputView } from '../../parts/preview/OutputView'
import { setWide, useWide } from '../../parts/preview/wide'
import { go, outputRoute, replace, taskRoute } from '../../shell/nav'
import { usePaneLabels } from './pane-labels'
import { RunBench } from './RunBench'
import { RunList } from './RunList'
import { runLetters } from './runs'
import { ClosePane, type SplitChoice, SplitMenu } from './SplitMenu'
import { arrange, idOf, isOutPane, isRunPane, LIST, openBeside, outPane, runPane, useTaskPanes } from './task-panes'
import { NO_OUTPUTS, NO_RUNS, TaskChat, useTaskRoom } from './TaskChat'

const FIRST = paneLeaf(LIST)
/** Run 의 머리 · 기록 · 입력칸이 겹치지 않는 크기 (px) */
const PANE_MIN = { w: 320, h: 400 }
/** Run 목록만 있을 때: 오른쪽 칸이 줄어드는 만큼 따라 준다 */
const LIST_MIN = { w: 260, h: 200 }

export function TaskBench({ taskRef, live, waits, runId, out, seq, active, onPanes }: { taskRef: string; live?: LiveKind; waits?: boolean; runId?: string; out?: string; seq?: number; active: boolean; onPanes?: (open: boolean) => void }) {
  const t = useT()
  const { detail, runs, outputs } = useTaskRoom(taskRef, active)
  const labels = usePaneLabels()
  const wide = useWide()
  const items = outputs.data?.items ?? NO_OUTPUTS
  const list = runs.data?.items ?? NO_RUNS
  const [kept, setTree] = useTaskPanes(taskRef)
  const saved = kept ?? FIRST
  const [picked, setPicked] = React.useState<string | null>(null)

  const want = runId ? runPane(runId) : out ? outPane(out) : null
  const exists = (o: string) => (isRunPane(o) ? !runs.data || list.some((r) => r.id === idOf(o)) : !outputs.data || items.some((p) => p.id === idOf(o)))
  const tree = arrange(saved, want && exists(want) ? want : null, picked, exists)
  const all = paneLeaves(tree)
  const selected = want && hasPane(tree, want) ? want : picked && hasPane(tree, picked) ? picked : all[0]!
  const expanded = !isLeaf(tree) || tree.open !== LIST
  const same = !kept || JSON.stringify(tree) === JSON.stringify(kept)
  React.useEffect(() => {
    if (!same) setTree(tree)
  }, [same])
  // 주소가 Run 을 떠났고 칸이 그것 하나뿐이었으면 Run 목록으로 돌아간다 (뒤로 가기 · 방을 다시 누르기)
  const before = React.useRef(want)
  React.useEffect(() => {
    const was = before.current
    before.current = want
    if (was && !want && isLeaf(tree) && tree.open === was) setTree(paneLeaf(LIST))
  }, [want])
  React.useEffect(() => () => setWide(false), [])
  // Run 목록만 남으면 「하나만 보기」도 끝난다: 끄는 단추가 함께 사라진다
  React.useEffect(() => {
    if (!expanded) setWide(false)
  }, [expanded])
  React.useEffect(() => onPanes?.(expanded), [expanded])
  React.useEffect(() => () => onPanes?.(false), [])

  const seen = React.useRef<string[]>([])
  React.useEffect(() => {
    seen.current = [selected, ...seen.current.filter((o) => o !== selected)]
  }, [selected])

  const routeOf = (o: string) => (isRunPane(o) ? taskRoute(taskRef, idOf(o)) : isOutPane(o) ? outputRoute(taskRef, idOf(o)) : taskRoute(taskRef))
  const select = (o: string) => {
    setPicked(o)
    if (o !== selected) replace(routeOf(o))
  }
  /** 이 칸에서 다른 것을 연다. 이미 열려 있으면 그 칸을 고른다 */
  const openIn = (from: string, o: string) => {
    if (!hasPane(tree, o)) setTree(replacePane(tree, from, o))
    setPicked(o)
    go(routeOf(o))
  }
  const beside = (from: string, o: string, side: PaneSide) => {
    setTree(openBeside(tree, from, o, side))
    setWide(false)
    setPicked(o)
    go(routeOf(o))
  }
  const back = (from: string) => {
    if (hasPane(tree, LIST)) return close(from)
    openIn(from, LIST)
  }
  const close = (o: string) => {
    const next = closePane(tree, o) ?? paneLeaf(LIST)
    setTree(next)
    if (o !== selected) return
    const to = seen.current.find((x) => x !== o && hasPane(next, x)) ?? paneLeaves(next)[0]!
    setPicked(to)
    replace(routeOf(to))
  }
  /** 왼쪽 대화의 결과물 카드: 열린 결과물 칸에서, 없으면 고른 칸에서 */
  const openOutput = (id: string) => openIn(all.find(isOutPane) ?? selected, outPane(id))

  const letters = React.useMemo(() => runLetters(list), [list])
  const choicesFor = (from: string): SplitChoice[] => {
    const closed = [...list].sort((a, b) => a.started_at.localeCompare(b.started_at)).filter((r) => !hasPane(tree, runPane(r.id)))
    const result = items.find((p) => !hasPane(tree, outPane(p.id)))
    return [
      ...closed.map((r) => ({ key: r.id, label: t('chat.run_label', { n: letters.get(r.id) ?? '' }), icon: <Play />, onSelect: (side: PaneSide) => beside(from, runPane(r.id), side) })),
      ...(result ? [{ key: 'out', label: t('chat.outputs_n', { n: items.length }), icon: <FileStack />, onSelect: (side: PaneSide) => beside(from, outPane(result.id), side) }] : []),
      ...(hasPane(tree, LIST) ? [] : [{ key: LIST, label: t('chat.runs'), icon: <List />, onSelect: (side: PaneSide) => beside(from, LIST, side) }]),
    ]
  }
  const tools = (o: string, pane: PaneControl) => {
    const choices = choicesFor(o)
    return (
      <>
        {choices.length ? <SplitMenu side={pane.rect.w >= 641 || pane.rect.h < 401 ? 'right' : 'bottom'} choices={choices} /> : null}
        {pane.many ? <ClosePane onClose={() => close(o)} /> : null}
      </>
    )
  }
  const onTree = (next: PaneNode, opened?: string) => {
    setTree(next)
    if (!opened) return
    setWide(false)
    select(opened)
  }
  // 끌어 놓아 여는 것: 이 할 일의 Run · 결과물 · Run 목록
  const accepts = (o: string) => o === LIST || (isRunPane(o) ? list.some((r) => r.id === idOf(o)) : isOutPane(o) && items.some((p) => p.id === idOf(o)))
  // 하나뿐인 Run · 결과물을 제 가장자리에 끌어 놓으면, 남는 자리에 Run 목록이 열린다
  const ownSplit = (o: string) => (o === LIST ? null : { open: LIST, note: t('chat.pane_drop_runs_beside') })
  const hint = t('chat.pane_drag_open')
  const runDrag = (r: Run, label: string) => paneDragProps(runPane(r.id), { title: label, hint })
  const outputDrag = (p: Preview) => paneDragProps(outPane(p.id), { title: p.name, hint })

  if (!kept && !want) return <SkeletonList className="p-4" rows={6} />
  const folded = wide && expanded
  return (
    <Split key={expanded ? 'run' : 'list'} orientation="horizontal" className="h-full" storageKey={expanded ? 'taskbench-run' : 'taskbench'}>
      <SplitPanel id="left" hidden={folded} minSize={expanded ? 280 : 360} maxSize={expanded ? 900 : undefined} defaultSize={expanded ? 380 : undefined} groupResizeBehavior={expanded ? 'preserve-pixel-size' : undefined}>
        {/* 크게 보는 동안에는 할 일 대화가 가려진다 */}
        <TaskChat taskRef={taskRef} detail={detail} outputs={items} live={live} waits={waits} seq={seq} active={active} seen={active && !folded} compact={expanded} onOutput={openOutput} outputDrag={outputDrag} />
      </SplitPanel>
      <ResizeHandle label={t('chat.resize')} hidden={folded} />
      <SplitPanel
        id="right"
        minSize={expanded ? 420 : 260}
        maxSize={expanded ? undefined : 900}
        defaultSize={expanded ? undefined : 340}
        groupResizeBehavior={expanded ? undefined : 'preserve-pixel-size'}
      >
        {/* Run 목록만 있을 때도 칸이다: Run 카드 · 결과물 카드를 가장자리에 끌어 놓아 나눈다. Run 하나만 열려 있을 때는 그 제목 줄 · 탭을 제 가장자리에 놓아 나눈다 */}
        <PaneGrid tree={tree} onTree={onTree} selected={selected} onSelect={select} only={wide && expanded ? selected : null} min={expanded ? PANE_MIN : LIST_MIN} accepts={accepts} beside={ownSplit} labels={labels}>
          {(o, pane) => {
            const run = isRunPane(o) ? list.find((r) => r.id === idOf(o)) : undefined
            const on = active && pane.shown
            if (run)
              return (
                <RunBench key={run.id} taskRef={taskRef} runs={list} run={run} outputs={items} active={on} reload={runs.reload} pane={pane} tools={tools(o, pane)} outputsOpen={all.some(isOutPane)} onBack={() => back(o)} onRun={(id) => (hasPane(tree, runPane(id)) ? select(runPane(id)) : openIn(o, runPane(id)))} dragOf={runDrag} outputDrag={outputDrag} />
              )
            if (isOutPane(o))
              return (
                <div className="flex h-full min-h-0 flex-col bg-bg" data-testid="outputs-pane">
                  <PaneHead
                    {...pane.grip({ title: t('chat.outputs') })}
                    leading={
                      <Button size="sm" variant="ghost" className="-ml-2" onClick={() => back(o)} data-testid="back-outputs">
                        <ArrowLeft />
                        {t('chat.runs')}
                      </Button>
                    }
                    title={t('chat.outputs')}
                    count={items.length}
                    actions={tools(o, pane)}
                  />
                  <div className="min-h-0 flex-1">
                    <OutputView task={taskRef} items={items} value={idOf(o)} onChange={(id) => (hasPane(tree, outPane(id)) ? select(outPane(id)) : openIn(o, outPane(id)))} runs={list} active={on} showMaker dragOf={outputDrag} />
                  </div>
                </div>
              )
            if (o !== LIST) return null
            return <RunList taskRef={taskRef} runs={runs.data?.items} loading={runs.loading} selected={runId} active={on} onStarted={runs.reload} outputs={items} pane={pane} tools={expanded ? tools(o, pane) : undefined} dragOf={runDrag} />
          }}
        </PaneGrid>
      </SplitPanel>
    </Split>
  )
}
