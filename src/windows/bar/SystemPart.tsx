import { Icon, type IconName } from '../../components/Icon'
import { ipc, type System } from '../../ipc'
import { t } from '../../strings'

export function networkIcon(n: System['network']): IconName {
  if (!n) return 'offline'
  if (!n.wifi) return 'ethernet'
  return n.bars >= 3 ? 'wifi' : n.bars === 2 ? 'wifiMedium' : 'wifiWeak'
}

export function soundIcon(v: NonNullable<System['volume']>): IconName {
  if (v.muted || v.level === 0) return 'muted'
  return v.level < 50 ? 'soundLow' : 'sound'
}

function Battery({ battery }: { battery: NonNullable<System['battery']> }) {
  const label = t.system.battery(battery.level, battery.plugged)
  return (
    <span className="system-icon" role="img" aria-label={label} title={label} data-low={battery.level <= 20 && !battery.plugged}>
      <svg className="icon" viewBox="0 0 24 24" style={{ width: 23, height: 23 }} aria-hidden="true">
        <rect x="2.5" y="7.5" width="16.5" height="9" rx="2.5" />
        <path d="M21.5 10.8v2.4" />
        <rect x="4.7" y="9.7" width={(12.1 * battery.level) / 100} height="4.6" rx="1" fill="currentColor" stroke="none" />
        {battery.plugged && <path className="battery-bolt" d="M11.8 5.6L8.4 12.4h3.2l-1.4 6 4.6-7.6h-3.2z" />}
      </svg>
    </span>
  )
}

export function SystemPart({ system, dashboard }: { system: System; dashboard: boolean }) {
  const { language, network, volume, battery, microphone } = system
  const mic = microphone.length ? t.system.microphone(microphone.filter(Boolean).join(', ')) : ''
  const net = network ? t.system.network(network.name, network.internet) : t.system.offline
  return (
    <>
      {mic && (
        <span className="system-mic" role="img" aria-label={mic} title={mic}>
          <Icon name="mic" />
        </span>
      )}
      {language && (
        <button type="button" className="system-language hover" aria-label={t.system.language(language.name)} title={t.system.language(language.name)} onClick={() => void ipc.nextLanguage()}>
          {language.short}
        </button>
      )}
      <button type="button" className="system-icons hover" aria-label={t.dashboard.toggle} aria-expanded={dashboard} onClick={() => void ipc.dashboard(!dashboard)}>
        <span className="system-icon" role="img" aria-label={net} title={net} data-dim={!network?.internet}>
          <Icon name={networkIcon(network)} />
        </span>
        {volume && (
          <span className="system-icon" role="img" aria-label={t.system.volume(volume.level, volume.muted)} title={t.system.volume(volume.level, volume.muted)}>
            <Icon name={soundIcon(volume)} />
          </span>
        )}
        {battery && <Battery battery={battery} />}
      </button>
    </>
  )
}
