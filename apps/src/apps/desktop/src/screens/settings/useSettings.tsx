// settings.get 을 한 곳에서 들고, 서버 `changed` 이벤트가 오면 다시 읽는다.
import * as React from 'react'
import { call, onServerEvent, type SettingsView } from '../../api'
import { setLang } from '../../i18n'
import { setTheme } from '../../theme'

interface Ctx {
  data: SettingsView | null
  error: string | null
  reload: () => Promise<void>
}

const SettingsCtx = React.createContext<Ctx>({ data: null, error: null, reload: async () => {} })

export function SettingsProvider({ children }: { children: React.ReactNode }) {
  const [data, setData] = React.useState<SettingsView | null>(null)
  const [error, setError] = React.useState<string | null>(null)
  const reload = React.useCallback(async () => {
    try {
      const v = await call<SettingsView>('settings.get')
      setData(v)
      setError(null)
      setLang(v.language)
      setTheme(v.theme)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }, [])
  React.useEffect(() => {
    void reload()
    const off = onServerEvent((e) => {
      if (e.kind === 'changed' && (e.data.scope === 'settings' || e.data.scope === 'secrets')) void reload()
    })
    // 서버가 늦게 떠도 다시 읽는다
    const iv = window.setInterval(() => {
      if (!data) void reload()
    }, 3000)
    return () => {
      off()
      window.clearInterval(iv)
    }
  }, [reload, data])
  return <SettingsCtx.Provider value={{ data, error, reload }}>{children}</SettingsCtx.Provider>
}

export function useSettings(): Ctx {
  return React.useContext(SettingsCtx)
}
