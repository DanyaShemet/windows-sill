<h1 align="center">Sill</h1>

<p align="center">
  <b>Та сама Windows 11, тільки на неї хочеться дивитися.</b><br>
  Острів із музикою вгорі, док унизу, віджети там, де зручно тобі.<br>
  Набридло? Один клік, і все як було.
</p>

<p align="center">
  <a href="https://github.com/DanyaShemet/windows-sill/releases/latest"><img src="docs/images/download.svg" width="220" alt="Завантажити для Windows 11"></a>
</p>

<p align="center">
  <img src="docs/images/hero.jpg" alt="Робочий стіл Windows 11 із Sill: годинник, острів, смуга, віджети й док на світлій темі Heath">
</p>

<table>
  <tr>
    <td width="33%" valign="top">
      <img src="docs/images/widgets.jpg" alt="Віджети процесора, пам'яті та розробки">
      <h3>Віджети</h3>
      Годинник, музика, процесор, пам'ять, батарея.
    </td>
    <td width="33%" valign="top">
      <img src="docs/images/dashboard.jpg" alt="Дашборд із перемикачами, календарем, навантаженням і гучністю">
      <h3>Дашборд</h3>
      Усе швидке за одним кліком по годиннику.
    </td>
    <td width="33%" valign="top">
      <img src="docs/images/monitor.jpg" alt="Монітор ресурсів: пам'ять, відеопам'ять і процесор">
      <h3>Монітор ресурсів</h3>
      Що займає пам'ять і процесор.
    </td>
  </tr>
</table>

### Розклади все по-своєму

![Режим редагування: сітка столу, віджети в рамках, панель додавання](docs/images/edit.jpg)

### Живі шпалери з Wallpaper Engine

Вибирай їх просто в Sill, а акцент підлаштується під кольори.

![Робочий стіл із Sill поверх живої шпалери, акцент узято з її кольорів](docs/images/live.jpg)

![Розділ Wallpapers: поточна жива шпалера, її кольори й бібліотека Wallpaper Engine](docs/images/wallpapers.jpg)

### А ще

- **Острів:** музика, таймер зосередження, гучність.
- **Док:** закріплені й відкриті програми з мініатюрами вікон.
- **«Пуск»:** пошук програм і файлів, власні групи.
- **Теми:** готові пресети або свої.
- **Developer tools:** WSL, сесії Claude Code, MCP-сервери. Типово вимкнено.

## Вимкнув, і все як було

- Не змінює системних файлів і не просить прав адміністратора.
- Не звертається до мережі без дозволу.
- Якщо Sill впаде, окремий процес поверне Windows звичний вигляд.
- Аварійна комбінація: <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>Q</kbd>.

## Перший запуск

Інсталятор без сертифіката видавця, тому SmartScreen попередить: «Докладніше» → «Усе одно запустити».

Налаштування відкриває логотип Sill у смузі, вихід там само: «Restore Windows».

<details>
<summary><b>Скільки ресурсів займає</b></summary>
<br>

| | У спокої | За робочий день |
| --- | --- | --- |
| Процесор | 0,3–1,7% | в середньому 0,4–0,5% |
| Пам'ять Sill | 240–265 МБ | в середньому 200–220 МБ |
| Композитор Windows (dwm.exe) | ще 55–270 МБ | не міряли |
| Відеопам'ять | ще 30–100 МБ | не міряли |

Заміряно 29.12.2026: 16 логічних ядер, екран 2880×1800, усі панелі та віджети. Під час безперервної анімації процесор доходить до 5%.

</details>

<details>
<summary><b>Розробка</b></summary>
<br>

Потрібні Windows 11, Rust, Node, pnpm, Visual Studio Build Tools (C++) і WebView2.

```
pnpm install
pnpm tauri dev
pnpm tauri build --no-bundle
pnpm typecheck && pnpm test
cd src-tauri && cargo test && cargo clippy --all-targets
```

Випуск версії: `pnpm release X.Y.Z`, потрібен ключ підпису `~/.tauri/sill.key`.
Структура й причини рішень: [docs/architecture.md](docs/architecture.md).

</details>

[Що далі](NEXT.md) · [Як влаштовано](docs/architecture.md)

<sub>Знімки справжні. Живі шпалери належать їхнім авторам у Steam Workshop і до Sill не входять.</sub>
