---
title: "Конфігурація"
---

UDSpace читає один файл TOML:

```text
~/.config/udspace/udspace.toml
```

Якщо `XDG_CONFIG_HOME` містить абсолютний шлях, файл шукається в
`$XDG_CONFIG_HOME/udspace/udspace.toml`. Щоб побачити шлях, який UDSpace використовує на вашому
комп'ютері:

```sh
udspace --config-path
```

Файл може бути символічним посиланням, тож його зручно тримати в репозиторії з dotfiles. UDSpace
перечитує конфігурацію, коли файл змінюється, а команда `reload-config` робить це на вимогу.

## Перевірка конфігурації

```sh
udspace --check-config
```

Команда читає конфігурацію і друкує або короткий підсумок, або кожну знайдену проблему з файлом,
рядком і стовпцем:

```text
udspace.toml:2:21: `accordion-padding` must be an integer, found a string
udspace.toml:7:5: unknown key `gaps.inner.diagonal`
```

Щоб перевірити файл в іншому місці, вкажіть шлях: `udspace --check-config path/to/file.toml`.

UDSpace суворий: невідомий ключ або значення не того типу — це проблема, яку він не ігнорує. Якщо
в конфігурації є проблеми, UDSpace далі працює з останньою конфігурацією, що завантажилася. Якщо
файлу конфігурації немає, використовується вбудована конфігурація з режимами `main` і `service`.

## Налаштування

Налаштування, яке ви не вказали, зберігає значення за замовчуванням.


| Ключ | Тип | Значення |
| --- | --- | --- |
| `config-version` | ціле число | Версія формату конфігурації. Якщо вказано, має бути `2`. |
| `start-at-login` | логічне | Запускати UDSpace під час входу в систему. |
| `after-startup-command` | список команд | Команди, які виконуються після запуску UDSpace. |
| `default-root-container-layout` | `'tiles'` або `'accordion'` | Макет нового робочого простору. |
| `default-root-container-orientation` | `'horizontal'`, `'vertical'` або `'auto'` | Орієнтація нового робочого простору. `'auto'` — горизонтальна на широких моніторах і вертикальна на високих. |
| `accordion-padding` | ціле число (пікселі) | Наскільки сусідні вікна визирають у макеті accordion. |
| `enable-normalization-flatten-containers` | логічне | Прибирати контейнери, в яких лишився один елемент. |
| `enable-normalization-opposite-orientation-for-nested-containers` | логічне | Давати вкладеному контейнеру орієнтацію, протилежну батьківській. |
| `persistent-workspaces` | список назв | Робочі простори, які існують, навіть коли порожні. |
| `automatically-unhide-macos-hidden-apps` | логічне | Одразу скасовувати системну дію «Сховати» (Cmd-H). |
| `on-focused-monitor-changed` | список команд | Команди, які виконуються, коли фокус переходить на інший монітор. |
| `on-mode-changed` | список команд | Команди, які виконуються, коли змінюється режим комбінацій клавіш. |

## Відступи

```toml
[gaps]
    inner.horizontal = 3
    inner.vertical =   3
    outer.left =       3
    outer.bottom =     3
    outer.top =        3
    outer.right =      3
```

Відступи `inner` — між вікнами; `outer` — між вікнами та краєм монітора. Усі значення в пікселях.

## Розкладка клавіатури

```toml
[key-mapping]
    preset = 'qwerty'
```

## Комбінації клавіш і режими

Комбінації клавіш належать до режимів. Режим `main` обов'язковий і активний після запуску.

```toml
[mode.main.binding]
    alt-h = 'focus left'
    alt-shift-h = 'move left'
    alt-1 = 'workspace 1'
    alt-shift-semicolon = 'mode service'

[mode.service.binding]
    esc = ['reload-config', 'mode main']
```

Комбінація записується як модифікатори та одна клавіша, з'єднані знаком `-`. Модифікатори: `cmd`,
`alt`, `ctrl` і `shift`. Значення — одна команда або список команд, що виконуються по черзі. Усі
команди перелічено на сторінці [Команди](../commands/).
