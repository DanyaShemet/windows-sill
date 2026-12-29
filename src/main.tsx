import { createRoot } from 'react-dom/client'
import { currentWindow, ipc } from './ipc'
import './styles/base.css'
import { useAppearance } from './useAppearance'
import { useBackendValue } from './useBackendValue'
import { Bar } from './windows/Bar'
import { Dashboard } from './windows/Dashboard'
import { Desktop } from './windows/Desktop'
import { Dock } from './windows/Dock'
import { Island } from './windows/Island'
import { Monitor } from './windows/Monitor'
import { Settings } from './windows/Settings'
import { Start } from './windows/Start'

function App() {
  const settings = useBackendValue(ipc.getSettings, 'settings')
  useAppearance(settings)
  if (!settings) return null
  switch (currentWindow.label) {
    case 'settings':
      return <Settings settings={settings} />
    case 'desktop':
      return <Desktop settings={settings} />
    case 'dock':
      return <Dock settings={settings} />
    case 'island':
      return <Island settings={settings} />
    case 'dashboard':
      return <Dashboard settings={settings} />
    case 'monitor':
      return <Monitor settings={settings} />
    case 'start':
      return <Start settings={settings} />
    default:
      return <Bar settings={settings} />
  }
}

createRoot(document.getElementById('root')!).render(<App />)
