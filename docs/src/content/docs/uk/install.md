---
title: "Встановлення"
---

## Homebrew (macOS)

```sh
brew install --cask vasylherman/tap/udspace
```

Це встановлює `UDSpace.app`, готовий універсальний застосунок (Apple silicon та Intel), і додає
команду `udspace` до шляху пошуку. Нічого не компілюється, тож Xcode чи Command Line Tools не
потрібні. UDSpace потребує macOS 26 або новішої. Щоб оновити:

```sh
brew upgrade --cask udspace
```

Перевірте, що встановлено:

```sh
udspace --version
udspace --config-path
```

## Перший запуск

```sh
open -a UDSpace
```

UDSpace впорядковує вікна інших застосунків, а macOS дозволяє це лише застосункам, які ви
схвалили. Під час першого запуску UDSpace показує діалог, який це пояснює.

1. Натисніть **Open System Settings**. macOS відкриє потрібну сторінку, де в списку вже є UDSpace,
   і ще раз запитає у власному діалозі; там теж виберіть **Open System Settings**.
2. Увімкніть перемикач біля UDSpace.

Сторінка розташована в Privacy & Security. У macOS 27 вона називається **Device Control and Data
Access**, а в macOS 26 — **Accessibility**. Це не пункт Accessibility на бічній панелі, а UDSpace
з'являється у списку лише після натискання кнопки.

UDSpace помітить це сам і продовжить роботу; перезапускати його не потрібно. Щоб перевірити стан
пізніше:

```sh
udspace --check-permission
```

- Запускайте UDSpace командою `open -a UDSpace`, а не набираючи `udspace` у терміналі. З термінала
  macOS просить дозвіл від імені застосунку термінала.
- Дозвіл зберігається після оновлень через Homebrew, доки випуск підписано тим самим
  сертифікатом. UDSpace підписано власним сертифікатом, а не виданим Apple, тому Homebrew знімає
  позначку завантаження, яка інакше заблокувала б перший запуск.
- UDSpace не має значка в Dock. Він показує активний робочий простір у рядку меню; дивіться
  [Значок у рядку меню](../menu-bar/).

## Рекомендовані налаштування macOS

Кілька налаштувань macOS роблять роботу з UDSpace зручнішою. Виконайте один раз:

```sh
defaults write com.apple.universalaccess reduceMotion -bool true
defaults write com.apple.Accessibility ReduceMotionEnabled -bool true
defaults write com.apple.dock expose-group-apps -bool true
defaults write com.apple.dock autohide -bool true
defaults write com.apple.dock tilesize -int 16
killall Dock
```

| Налаштування | Що це дає |
| --- | --- |
| Reduce motion (перші два рядки) | Робочий стіл не з'їжджає вбік, коли ви перемикаєтеся на вікно в повноекранному режимі macOS або з нього: екран змінюється коротким згасанням. |
| `expose-group-apps` | Mission Control показує вікна робочих просторів, яких не видно, у зручному розмірі, згруповані за застосунками, а не крихітними мініатюрами в кутку. |
| `autohide`, `tilesize` | Dock ховається, доки вказівник не торкнеться його краю, тож плитки отримують його місце, а коли він з'являється, то має найменший розмір, який дозволяє macOS. |

Ті самі перемикачі є в System Settings: **Accessibility → Display → Reduce motion** і
**Desktop & Dock → Mission Control → Group windows by application**, а розмір Dock і
**Automatically hide and show the Dock** — у **Desktop & Dock**. Щоб скасувати:

```sh
defaults delete com.apple.universalaccess reduceMotion
defaults delete com.apple.Accessibility ReduceMotionEnabled
defaults delete com.apple.dock expose-group-apps
defaults delete com.apple.dock autohide
defaults delete com.apple.dock tilesize
killall Dock
```

## Зупинити UDSpace

Оберіть **Quit UDSpace** у меню значка в рядку меню або виконайте:

```sh
pkill -x udspace
```

UDSpace спершу повертає кожне вікно, яке він прибрав з поля зору, а тоді завершує роботу.
Видалення чи оновлення через Homebrew робить те саме, як і сам UDSpace, коли якась його частина
дає збій.

Вікна лишаються поза полем зору лише після примусового завершення: `kill -9` або вимкнення
живлення комп'ютера. Запустіть UDSpace знову, і він поверне ці вікна в розкладку.

## Ubuntu (.deb)

Кожен реліз має пакет `.deb` для Ubuntu 24.04 і 26.04, для x86_64 (`amd64`) і ARM (`arm64`), на
[сторінці релізів](https://github.com/VasylHerman/UDSpace/releases). Завантажте пакет для своєї
машини (`dpkg --print-architecture` підкаже, який) і встановіть його:

```sh
sudo apt install ./udspace_<version>_"$(dpkg --print-architecture)".deb
```

Пакет встановлює дві частини для всіх користувачів машини: команду `udspace` у `/usr/bin` і
розширення GNOME Shell у `/usr/share/gnome-shell/extensions/udspace@vasylherman.github.io`.
Служби він не встановлює: UDSpace запускається сам під час входу, лише якщо ви попросите про це
в конфігурації.

1. Вийдіть із сеансу й увійдіть знову, щоб GNOME Shell знайшов нове розширення.
2. Увімкніть розширення:

   ```sh
   gnome-extensions enable udspace@vasylherman.github.io
   ```

3. Один раз запустіть UDSpace командою `udspace &`. Якщо в конфігурації вказано
   `start-at-login = true`, запущений UDSpace сам запише й увімкне власну службу користувача
   systemd, і відтоді запускатиметься з кожним входом.

Сторінка [Linux](../linux/#налаштування) веде далі, до власної конфігурації, і перелічує
[підтримувані версії](../linux/#підтримувані-версії).

Щоб оновити, встановіть так само пакет нової версії.

## Завантаження

Усі версії є на [сторінці релізів](https://github.com/VasylHerman/UDSpace/releases), поруч із
кожним архівом лежить файл із контрольною сумою.

## Із вихідного коду

Потрібен [mise](https://mise.jdx.dev): він сам встановить зафіксовану версію Rust.

```sh
git clone https://github.com/VasylHerman/UDSpace
cd UDSpace
mise install
mise run build
```

Бінарний файл з'явиться в `target/release/udspace`. `mise run dist` збирає підписаний
`UDSpace.app`; налаштування підпису описано на сторінці [Development](../development/) (англійською).

## Видалення

На macOS:

```sh
brew uninstall --cask udspace
```

На Ubuntu, якщо ви задали `start-at-login = true`, спершу змініть це на `false`, поки UDSpace
працює: тоді UDSpace вимкне й видалить службу користувача, яку записав у
`~/.config/systemd/user`. Пакет про цю службу не знає, і видалення пакета її не прибирає. Потім:

```sh
sudo apt remove udspace
```

Це видаляє команду `udspace` і розширення. Вийдіть із сеансу й увійдіть знову, щоб GNOME Shell
вивантажив розширення.
