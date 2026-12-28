import './Menu.css'

export interface MenuItem {
  label: string
  run: () => void
}

export function Menu({ items, onDone }: { items: MenuItem[]; onDone: () => void }) {
  return (
    <div className="surface menu" role="menu" data-margin={12}>
      {items.map((item) => (
        <button
          key={item.label}
          type="button"
          role="menuitem"
          className="menu-item hover"
          onClick={() => {
            onDone()
            item.run()
          }}
        >
          {item.label}
        </button>
      ))}
    </div>
  )
}
