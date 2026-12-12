---
title: "Правила для вікон"
---

Правило для вікон виконує команди, коли UDSpace вперше бачить вікно. Найчастіше так відправляють
кожен застосунок на власний робочий простір.

```toml
[[on-window-detected]]
if.app-id = 'com.apple.mail'
run = 'move-node-to-workspace M'
```

Правила перевіряються в тому порядку, в якому записані у файлі.

- Перевірка зупиняється на першому правилі, що спрацювало. Додайте до правила
  `check-further-callbacks = true`, щоб перейти до наступних правил.
- `run` — це одна команда або список команд. Вони діють на виявлене вікно, а не на активне, і
  фокус за вікном не переходить.
- Правила виконуються один раз для кожного вікна. Пізніша зміна заголовка не запускає їх знову.
- Правило без умов спрацьовує для кожного вікна.
- Про неправильний регулярний вираз повідомляє `udspace --check-config`.

## Умови

Мають виконатися всі умови одного правила.

| Ключ | Коли спрацьовує |
| --- | --- |
| `if.app-id` | Ідентифікатор застосунку дорівнює цьому значенню (на macOS це bundle identifier, на Linux це назва його файлу `.desktop` або клас його вікна). |
| `if.app-name-regex-substring` | Назва застосунку містить збіг із цим регулярним виразом (без урахування регістру). |
| `if.window-title-regex-substring` | Заголовок вікна містить збіг із цим регулярним виразом (без урахування регістру). |
| `if.workspace` | Вікно з'явилося на цьому робочому просторі. |
| `if.during-startup` | `true`: лише під час запуску UDSpace. `false`: лише після нього. |

## Приклад кожної умови

Правило для кожної умови та одне, що їх поєднує.

```toml
# By the identifier of the application.
[[on-window-detected]]
if.app-id = 'com.apple.mail'
run = 'move-node-to-workspace mail'

# By a part of the name of the application.
[[on-window-detected]]
if.app-name-regex-substring = 'calendar|reminders'
run = 'move-node-to-workspace plan'

# By a part of the title of the window.
[[on-window-detected]]
if.window-title-regex-substring = '^Picture in Picture$'
run = 'layout floating'

# By the workspace the window appeared on.
[[on-window-detected]]
if.workspace = 'scratch'
run = 'layout floating'

# Only for windows that were open before UDSpace started.
[[on-window-detected]]
if.during-startup = true
if.app-id = 'com.apple.Notes'
run = 'move-node-to-workspace notes'

# Several conditions, several commands, and the rules after this one are checked too.
[[on-window-detected]]
if.app-id = 'com.apple.Terminal'
if.window-title-regex-substring = 'ssh'
check-further-callbacks = true
run = ['layout tiling', 'move-node-to-workspace 2']
```

## Як дізнатися ідентифікатор застосунку

Клацніть вікно застосунку й виконайте:

```sh
udspace focused-app-id
```

Команда друкує ідентифікатор саме так, як його порівнює `if.app-id`. На macOS ідентифікатор можна
дізнатися й без запущеного UDSpace:

```sh
osascript -e 'id of app "Mail"'
```

## Один файл для macOS і Linux

Застосунок має інший ідентифікатор на кожній платформі. Напишіть правило для кожного
ідентифікатора; правило для ідентифікатора, якого на платформі немає, там просто ніколи не
спрацьовує й завантажується без помилок.

```toml
[[on-window-detected]]
if.app-id = 'com.apple.mail'
run = 'move-node-to-workspace M'

[[on-window-detected]]
if.app-id = 'org.gnome.Evolution'
run = 'move-node-to-workspace M'
```

Правила лише для однієї платформи можна також записати в `[[platform.macos.on-window-detected]]`
або `[[platform.linux.on-window-detected]]`; вони перевіряються після спільних правил. Див.
[Один файл для macOS і Linux](../configuration/#один-файл-для-macos-і-linux).

## Як дізнатися ідентифікатор застосунку на Linux

У GNOME ідентифікатор застосунку це назва його файлу `.desktop` без `.desktop`, як-от
`org.gnome.Nautilus` для `org.gnome.Nautilus.desktop`. Застосунок без власного файлу `.desktop`
має той ідентифікатор, який дає своїм вікнам. Застосунок X11 без файлу `.desktop` не має
власного ідентифікатора: замість нього береться клас вікна, як-от `XTerm`.

`udspace list-windows --json` показує ідентифікатор кожного відкритого вікна в полі `app-id`.

```sh
udspace list-windows --json
```

## Як застосувати правила до вже відкритих вікон

```toml
[mode.main.binding]
    ctrl-alt-r = 'run-callback --for-every-window on-window-detected'
```

## Які вікна розкладаються

UDSpace вирішує, як поводитися з вікном, з того, що про нього повідомляє його застосунок.

| Поводження | Вікна |
| --- | --- |
| Розкладається | Звичайні вікна, розмір яких можна змінювати. |
| Плаває | Діалоги, панелі, як-от панель відкриття файлу, вікна сталого розміру, як-от калькулятор, і маленьке вікно «картинка в картинці», яке браузер відкриває для дзвінка чи відео, і звичайні вікна застосунків без значка в Dock, як-от вікно налаштувань чи нагадування застосунку з рядка меню. |
| Не чіпається | Списки підказок, спливні підказки та інші спливні елементи, які застосунок малює як вікна, а також панелі й спливні вікна застосунків без значка в Dock. `udspace list-windows` їх не показує. |

Щоб змінити поводження з вікном, додайте правило:

```toml
# Tile a window that floats.
[[on-window-detected]]
if.app-id = 'com.apple.calculator'
run = 'layout tiling'

# Float a window that is tiled.
[[on-window-detected]]
if.app-id = 'com.apple.Stickies'
run = 'layout floating'
```

Коли UDSpace поводиться з вікном неправильно, клацніть це вікно й виконайте:

```sh
udspace dump-windows
```

Команда друкує, що застосунок повідомляє про кожне своє вікно і як UDSpace з ним поводиться.
Додайте цей вивід до звіту про помилку. Він містить заголовки вікон; вилучіть ті, якими не хочете
ділитися.
