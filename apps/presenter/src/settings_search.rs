//! Search the labels inside a preference page as well as the page title.
use super::SettingsPage;

pub(super) fn labels(page: SettingsPage) -> &'static [(&'static str, &'static str)] {
    use SettingsPage::*;
    match page {
        Account => &[
            ("Sign In", "Войти"),
            ("Ekkya Studio", "Ekkya Studio"),
            ("Remember on this computer", "Запомнить на этом компьютере"),
            ("Sign out", "Выйти"),
        ],
        General => &[
            ("Active workspace", "Активное рабочее пространство"),
            (
                "Church integrations",
                "Интеграции с религиозными организациями",
            ),
            ("Bible", "Библия"),
            ("Crash reports", "Отчеты о сбоях"),
            ("Analytics", "Аналитика"),
            ("Preferred language", "Предпочитаемый язык"),
            ("Copyright", "Авторские права"),
            ("Copyright Reporting", "Отчетность об авторских правах"),
        ],
        Updates => &[
            ("Installed version", "Установленная версия"),
            ("Release Notes", "Примечания к версии"),
            ("Check for updates", "Проверить обновления"),
            ("Beta updates", "Бета-обновления"),
            ("Update notifications", "Уведомления об обновлениях"),
        ],
        Screens => &[
            (
                "Enable screens at startup",
                "Автоматически включать экраны при запуске",
            ),
            ("Performance statistics", "Статистика производительности"),
            ("Ignore background colors", "Игнорировать цвета фона"),
            ("Rendering", "Отрисовка"),
            ("Time source", "Источник сигнала времени"),
            ("Bit depth", "Глубина бита"),
            ("GPU", "Графический процессор"),
            ("Configure Screens", "Настроить экраны"),
        ],
        Audio => &[
            ("Channel count", "Счетчик канала"),
            ("Inspector", "Инспектор"),
            ("Main", "Основные"),
            ("Device", "Устройство"),
            ("Routing", "Маршрутизация"),
            ("Level", "Уровень"),
            ("Delay", "Задержка"),
            ("SDI and NDI", "SDI и NDI"),
        ],
        Network => &[
            ("Enable network", "Включить сеть"),
            ("Network name", "Название сети"),
            ("IP address", "IP-адрес"),
            ("Port", "Порт"),
            ("Network Link", "Привязка сети"),
            ("Remote", "Пульт"),
            ("Stage app", "Приложение сцены"),
            ("TCP/IP", "TCP/IP"),
            ("API documentation", "Документация по API"),
        ],
        Inputs => &[
            ("Video inputs", "Видеовходы"),
            ("Audio inputs", "Аудиовходы"),
            ("AirCast receiver", "Приемник AirCast"),
            (
                "Input transition",
                "Продолжительность перехода для аудиовхода",
            ),
            ("NDI Input Discovery", "Обнаружение NDI-ввода"),
        ],
        Devices => &[("MIDI Map", "MIDI-карта")],
        Media => &[
            ("Manage media", "Управление медиафайлами"),
            ("Clean up media", "Очистить медиафайлы"),
            ("Video playback", "Воспроизведение видео"),
            ("Foreground media", "Медиафайл на переднем плане"),
            ("Alt-click", "Alt+щелчок"),
        ],
        Import => &[
            ("Scaling", "Масштабирование"),
            ("Image", "Изображение"),
            ("Video", "Видео"),
            ("Audio", "Аудио"),
            ("Foreground", "Передний план"),
            ("Background", "Задний план"),
            ("Playback behavior", "Поведение при воспроизведении"),
            ("End behavior", "Поведение для окончания"),
            ("Next behavior", "Следующее поведение"),
        ],
        Integrations => &[
            ("Planning Center", "Planning Center"),
            ("MultiTracks", "MultiTracks"),
            ("SongSelect by CCLI", "SongSelect от CCLI"),
            ("Resi", "Resi"),
            ("Amazing", "Потрясающе"),
        ],
        Groups => &[
            ("Group name", "Название группы"),
            ("Group color", "Цвет группы"),
            ("Key mappings", "Назначения клавиш"),
        ],
        Labels => &[
            ("Slide label", "Ярлык слайда"),
            ("Label color", "Цвет ярлыка"),
        ],
    }
}
pub(super) fn matching(page: SettingsPage, q: &str, ru: bool) -> Vec<&'static str> {
    if q.is_empty() {
        return vec![];
    }
    labels(page)
        .iter()
        .filter_map(|(e, r)| {
            if e.to_lowercase().contains(q) || r.to_lowercase().replace('ё', "е").contains(q) {
                Some(if ru { *r } else { *e })
            } else {
                None
            }
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_indexes_controls_in_both_languages() {
        assert_eq!(
            matching(SettingsPage::Devices, "midi", true),
            ["MIDI-карта"]
        );
        assert_eq!(
            matching(SettingsPage::General, "language", true),
            ["Предпочитаемый язык"]
        );
        assert!(matching(SettingsPage::Screens, "экраны", false).contains(&"Configure Screens"));
        assert!(matching(SettingsPage::Groups, "", true).is_empty());
    }
}
