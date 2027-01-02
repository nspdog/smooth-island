<p align="center">
  <img src="docs/images/island.webp" width="100%" alt="Smooth Island для Windows 11. Док, остров с музыкой и раскрытая панель с плеером и таймером.">
</p>

<p align="center">
  <strong><a href="https://github.com/nspdog/smooth-island/releases/download/island-0.7.1-grid/Smooth-Island-0.7.1-grid-win64.zip">Скачать для Windows 11 x64</a></strong>
  &nbsp;·&nbsp; <a href="docs/ISLAND.ru.md">Инструкция</a>
  &nbsp;·&nbsp; <a href="https://t.me/nspdev">Telegram</a>
  &nbsp;·&nbsp; <a href="docs/ISLAND.en.md">English</a>
</p>

Поставил [Smooth](https://github.com/fursonek/smooth) ради дока, а больше всего мне зашла панель с плеером, таймером и задачами.
Правда, постоянно держать в доке «Доброе утро, nspdog» мне быстро надоело.

Так появился **Smooth Island**. Я перенёс панель наверх и повесил её на <kbd>Alt</kbd> + <kbd>Пробел</kbd>.
Нажимаешь ещё раз — она прячется. Уведомления появляются сами, их можно смахнуть вверх или в сторону.

## Заодно переделал «Пуск» и док

![Проводник переезжает в правый край первого ряда, а вкладка Chrome закрепляется в доке](docs/images/start-chrome.webp)

По <kbd>Win</kbd> «Пуск» открывается по центру экрана. Хочешь поставить проводник в правый угол, а середину оставить пустой — просто перетащи его туда. Потяни за угол плитки, чтобы увеличить её. Перетащи один значок на другой, чтобы собрать папку.

Вкладку Chrome можно вытащить прямо в док. У сайта появится своя иконка, по клику откроется отдельное окно браузера. Удобно держать так YouTube и Confluence.

Чтобы изменить размер дока, наведи курсор на разделитель рядом с «Пуском» и покрути колёсико. Масштаб остальных окон не изменится.

В «Лимитах ИИ» можно вернуться к недавнему чату или набрать новый промпт. Отправку подтверждаешь в ChatGPT или Codex.

В виджете «Память» видно, кто съел всю оперативку. Теперь там же можно и снять задачу.

## Как запустить

Если переходишь с оригинала, закрой Smooth и сохрани копию `%LOCALAPPDATA%\Smooth`. Настройки общие.

Распакуй архив. Для обычного запуска открой `smooth.exe`. Если хочешь сначала посмотреть на док рядом со штатной панелью задач, вместо этого выполни `.\smooth.exe --try` в PowerShell из папки со сборкой.

> Сборка без цифровой подписи. Кнопка «Обновить сейчас» установит оригинальный Smooth поверх Island.
> Новые версии форка я выкладываю [в релизах](https://github.com/nspdog/smooth-island/releases).

[Сборка из исходников](docs/ISLAND.ru.md#сборка-из-исходников) · [Какие данные использует Smooth](docs/ISLAND.en.md#privacy) · [Как всё устроено](docs/DESIGN.md)

---

<a href="https://t.me/nspdev"><img align="right" width="106" src="docs/images/nspdev.svg" alt="nspdev. в Telegram"></a>

Форк [Smooth 0.7.1](https://github.com/fursonek/smooth/tree/v0.7.1) от [fursonek](https://github.com/fursonek). [Мой канал в Telegram](https://t.me/nspdev)

[GPL-3.0](LICENSE) · `motion`, `shapes` и `compose` — MIT или Apache-2.0. Данные о погоде — [Open-Meteo](https://open-meteo.com/) (CC BY 4.0).
