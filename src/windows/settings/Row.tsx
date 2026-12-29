import type { ReactNode } from 'react'
import { Icon, type IconName } from '../../components/Icon'

export function Row({ icon, name, hint, children }: { icon: IconName; name: string; hint?: string; children: ReactNode }) {
  return (
    <div className="settings-row">
      <Icon name={icon} />
      <div>
        <p className="settings-name">{name}</p>
        {hint && <p className="settings-hint">{hint}</p>}
      </div>
      {children}
    </div>
  )
}
