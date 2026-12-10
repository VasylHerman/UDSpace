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

```sh
brew uninstall --cask udspace
```
