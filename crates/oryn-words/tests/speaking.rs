use oryn_words::{Language, decimal, later, number, tr, translated};

#[test]
fn every_text_follows_the_language_that_is_spoken() {
    let texts = || {
        let count = 2000;
        [
            tr!("Cancel").to_string(),
            translated(later!("Size")).to_string(),
            tr!("Search in {folder}", folder = "Work"),
            tr!("{count} item", "{count} items", count = count),
            format!("{} {}", number(count), decimal(1.5)),
        ]
    };
    let english = [
        "Cancel",
        "Size",
        "Search in Work",
        "2,000 items",
        "2,000 1.5",
    ];
    assert_eq!(
        (Language::spoken().name(), texts()),
        ("English", english.map(String::from))
    );
    Language::RUSSIAN.speak();
    let russian = [
        "Отмена",
        "Размер",
        "Поиск в «Work»",
        "2\u{a0}000 объектов",
        "2\u{a0}000 1,5",
    ];
    assert_eq!(
        (Language::spoken().name(), texts()),
        ("Русский", russian.map(String::from))
    );
    Language::ENGLISH.speak();
    assert_eq!(texts(), english.map(String::from));
}
