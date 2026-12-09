---
title: "Команди"
---

Команди — це те, що виконує комбінація клавіш або правило для вікон. Нижче набір команд v1.

`udspace --list-commands` друкує цей список, а `udspace <command> --help` описує одну команду.

## Фокус і переміщення

| Команда | Що робить |
| --- | --- |
| `focus (left\|down\|up\|right)` | Переводить фокус на найближче вікно в цьому напрямку. |
| `move (left\|down\|up\|right)` | Переміщує активне вікно в цьому напрямку. |
| `swap (left\|down\|up\|right)` | Міняє активне вікно місцями із сусіднім. |
| `join-with (left\|down\|up\|right)` | Об'єднує активне вікно та сусіднє в новий контейнер. |
| `split (horizontal\|vertical\|opposite)` | Загортає активне вікно в новий контейнер із цією орієнтацією. |
| `focus-monitor (left\|down\|up\|right\|next\|prev)` | Переводить фокус на інший монітор. |
| `move-mouse (monitor-lazy-center\|monitor-force-center\|window-lazy-center\|window-force-center)` | Переміщує вказівник миші в центр активного монітора або вікна. Варіанти lazy нічого не роблять, якщо вказівник уже там. |

## Розмір і макет

| Команда | Що робить |
| --- | --- |
| `resize (smart\|width\|height) (+N\|-N\|N)` | Збільшує, зменшує або задає розмір активного вікна в пікселях. |
| `balance-sizes` | Робить усі вікна робочого простору однаковими за розміром. |
| `layout (tiles\|accordion\|horizontal\|vertical\|floating\|tiling)...` | Задає макет. Якщо назв кілька, перемикає на наступну після поточної. |
| `fullscreen` | Вмикає або вимикає повноекранний режим активного вікна в межах робочого простору. |
| `flatten-workspace-tree` | Скидає робочий простір до одного плоского контейнера. |

## Робочі простори та монітори

| Команда | Що робить |
| --- | --- |
| `workspace <name>` | Перемикає на робочий простір. |
| `workspace-back-and-forth` | Перемикає на попередній робочий простір. |
| `move-node-to-workspace <name>` | Відправляє активне вікно на робочий простір. |
| `move-node-to-monitor [--wrap-around] (left\|down\|up\|right\|next\|prev)` | Відправляє активне вікно на інший монітор. |
| `move-workspace-to-monitor [--wrap-around] (next\|prev)` | Переносить активний робочий простір на інший монітор. |
| `summon-workspace <name>` | Переносить робочий простір на активний монітор. |

## Вікна

| Команда | Що робить |
| --- | --- |
| `close` | Закриває активне вікно так само, як його кнопка закриття: застосунок усе ще може запитати про незбережену роботу. |
| `close-all-windows-but-current` | Закриває всі інші вікна робочого простору. |

## Сам UDSpace

| Команда | Що робить |
| --- | --- |
| `mode <name>` | Вмикає режим комбінацій клавіш. |
| `reload-config` | Перечитує файл конфігурації. Файл із помилками не завантажується, і чинна конфігурація лишається. |
| `run-callback [--for-every-window] on-window-detected` | Знову застосовує правила для вікон: до активного вікна або до всіх вікон. |

## Приклад кожної команди

Комбінація для кожної команди. Клавіші — лише приклад.

```toml
[mode.main.binding]
    # Focus and movement
    alt-h = 'focus left'
    alt-shift-h = 'move left'
    alt-ctrl-h = 'swap left'
    alt-shift-ctrl-h = 'join-with left'
    alt-v = 'split vertical'
    alt-period = 'focus-monitor next'
    alt-m = 'move-mouse window-lazy-center'

    # Size and layout
    alt-equal = 'resize smart +50'
    alt-minus = 'resize width -50'
    alt-0 = 'resize height 400'
    alt-b = 'balance-sizes'
    alt-slash = 'layout tiles horizontal vertical'
    alt-t = 'layout floating tiling'
    alt-f = 'fullscreen'
    alt-r = 'flatten-workspace-tree'

    # Workspaces and monitors
    alt-1 = 'workspace 1'
    alt-tab = 'workspace-back-and-forth'
    alt-shift-1 = 'move-node-to-workspace 1'
    alt-shift-period = 'move-node-to-monitor --wrap-around next'
    alt-shift-tab = 'move-workspace-to-monitor --wrap-around next'
    alt-s = 'summon-workspace mail'

    # Windows
    alt-q = 'close'
    alt-shift-q = 'close-all-windows-but-current'

    # UDSpace itself
    alt-shift-semicolon = 'mode service'
    alt-shift-r = 'reload-config'
    alt-ctrl-r = 'run-callback --for-every-window on-window-detected'

[mode.service.binding]
    # Several commands in one binding run in order.
    esc = ['reload-config', 'mode main']
```

## Як працюють команди з напрямком

`left` і `right` діють у найближчому горизонтальному контейнері навколо активного вікна; `up` і
`down` — у найближчому вертикальному.

- **`focus`** переходить до сусіда в цьому напрямку. Входячи в контейнер упоперек його орієнтації,
  вибирає вікно, яким там користувалися востаннє. На краю робочого простору переходить на монітор
  у цьому напрямку.
- **`move`** оминає сусіднє вікно, входить у сусідній контейнер або виходить зі свого контейнера
  на його краю. Якщо жоден контейнер навколо вікна не має такої орієнтації, решта робочого
  простору потрапляє в один контейнер, а вікно займає вибраний бік.
- **`swap`** міняє активне вікно місцями з тим, до якого дійшла б `focus`. Розміри лишаються за
  місцями.
- **`join-with`** поміщає активне вікно та його сусіда в новий контейнер, розташований упоперек
  напрямку. Сусідній контейнер приймає вікно в себе.
- **`split`** дає активному вікну власний контейнер. Потрібно
  `enable-normalization-flatten-containers = false`; інакше користуйтеся `join-with`.

Ці команди працюють із плитковими вікнами. Для плаваючого вікна вони нічого не змінюють і
повідомляють про це.

## Як працюють команди розміру й макета

- **`resize`** приймає пікселі: `+50` збільшує, `-50` зменшує, `50` задає розмір. `width` і `height`
  називають напрямок; `smart` бере напрямок контейнера навколо вікна. Сусіди ділять різницю
  пропорційно до своїх розмірів, і кожен зберігає щонайменше один піксель. Розміри зберігаються
  як частки, тому масштабуються разом із монітором.
- **`balance-sizes`** дає кожному вікну робочого простору рівну частку його контейнера.
- **`layout`** приймає одну або кілька назв і застосовує першу, яка ще не описує активне вікно.
  Тому повторення `layout tiles horizontal vertical` перемикає на плитки, а далі щоразу повертає
  контейнер; `layout floating tiling` виймає вікно з плиток і повертає його назад.
- **`fullscreen`** розгортає активне вікно на весь монітор без відступів, а повторення скасовує
  це. У робочому просторі може бути одне повноекранне вікно.
- **`flatten-workspace-tree`** прибирає всі вкладені контейнери: кожне вікно лежить безпосередньо
  в робочому просторі з рівною часткою.

Поки `enable-normalization-opposite-orientation-for-nested-containers` має значення true, змінити
орієнтацію може лише зовнішній контейнер робочого простору; вкладені підлаштовуються під нього.
