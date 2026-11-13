//! Tests for the Fshare API response parsing.

use super::*;

#[test]
fn parses_json_folder_pages() {
    let json = r#"{"items":[
            {"linkcode":"F1","name":"A Folder","type":"0","size":"0",
             "mimetype":"application/vnd.fshare-folder","path":"/folder/F1"},
            {"linkcode":"A1","name":"Movie.2020.mkv","type":"1","size":"123",
             "mimetype":"video/mp4","path":"/file/A1"}],
            "_links":{"next":{"href":"?page=2"}}}"#;
    let (items, has_next) = parse_folder_response(json).unwrap();
    assert_eq!(items.len(), 2);
    assert!(has_next);
    assert!(items[0].is_folder());
    assert!(!items[1].is_folder());
    assert_eq!(items[1].size, 123);
}

#[test]
fn parses_xml_folder_pages() {
    let xml = r#"<root><items><item><linkcode>X1</linkcode><name>File.mkv</name><type>1</type><size>42</size><mimetype>video/x-matroska</mimetype><path>/file/X1</path></item></items></root>"#;
    let (items, has_next) = parse_folder_response(xml).unwrap();
    assert_eq!(items.len(), 1);
    assert!(!has_next);
    assert_eq!(items[0].linkcode, "X1");
    assert_eq!(items[0].size, 42);
}

#[test]
fn an_html_page_parses_to_zero_items() {
    let (items, _) = parse_folder_response("<html><body>error</body></html>").unwrap();
    assert!(items.is_empty());
}

#[test]
fn json_file_response() {
    let json =
        r#"{"status":200,"current":{"name":"File.mkv","size":"900","linkcode":"F100","type":1}}"#;
    let item = parse_file_response(json).unwrap();
    assert_eq!(item.name, "File.mkv");
    assert_eq!(item.size, 900);
}

#[test]
fn a_404_status_in_the_body_is_not_found() {
    let json = r#"{"status":404}"#;
    assert!(parse_file_response(json).is_err());
}
