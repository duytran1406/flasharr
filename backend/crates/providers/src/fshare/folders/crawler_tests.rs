//! Tests for the Fshare folder crawler.

use super::*;

#[test]
fn catalog_items_carry_a_public_locator() {
    let folder = FolderApiItem {
        linkcode: "FC".to_owned(),
        name: "Show S01".to_owned(),
        item_type: "0".to_owned(),
        ..FolderApiItem::default()
    };
    let file = FolderApiItem {
        linkcode: "FX".to_owned(),
        name: "Show.S01E01.mkv".to_owned(),
        item_type: "1".to_owned(),
        ..FolderApiItem::default()
    };
    let source = SourceId::new("s").unwrap();
    let folder_item = catalog_item(&source, &folder);
    assert!(folder_item.is_folder);
    assert_eq!(
        folder_item.locator,
        Locator::HostedFile {
            url: SensitiveUrl::new("https://www.fshare.vn/folder/FC")
        }
    );
    let file_item = catalog_item(&source, &file);
    assert!(!file_item.is_folder);
    assert_eq!(
        file_item.locator,
        Locator::HostedFile {
            url: SensitiveUrl::new("https://www.fshare.vn/file/FX")
        }
    );
}
