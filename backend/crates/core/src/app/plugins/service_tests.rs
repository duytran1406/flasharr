//! Tests of [`PluginService`] against in-memory fakes.

use serde_json::json;

use super::*;
use crate::{
    app::plugins::test_plugin,
    domain::ErrorClass,
    testing::{FakeClock, InMemoryPluginInstanceRepo, InMemorySecretStore, SequentialIds},
};

struct Fixture {
    service: PluginService,
    secrets: Arc<InMemorySecretStore>,
    bus: Arc<EventBus>,
}

fn fixture() -> Fixture {
    let repo = Arc::new(InMemoryPluginInstanceRepo::new());
    let secrets = Arc::new(InMemorySecretStore::new());
    let bus = Arc::new(EventBus::new(32, 32));
    let clock = Arc::new(FakeClock::new(Timestamp(1_000)));
    let registry = Arc::new(Registry::new(
        vec![test_plugin::descriptor()],
        Arc::clone(&repo) as Arc<dyn PluginInstanceRepo>,
        Arc::clone(&secrets) as Arc<dyn SecretStore>,
    ));
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&bus),
        Arc::clone(&clock) as Arc<dyn Clock>,
    ));
    let service = PluginService::new(PluginServiceParts {
        registry,
        repo,
        secrets: Arc::clone(&secrets) as Arc<dyn SecretStore>,
        bus: Arc::clone(&bus),
        clock,
        ids: Arc::new(SequentialIds::new("inst-")),
        health,
    });
    Fixture {
        service,
        secrets,
        bus,
    }
}

fn input(name: &str, healthy: bool, token: Option<&str>) -> InstanceInput {
    let mut secrets = HashMap::new();
    if let Some(token) = token {
        secrets.insert("token".to_owned(), Some(token.to_owned()));
    }
    InstanceInput {
        name: name.into(),
        enabled: true,
        settings: json!({ "healthy": healthy })
            .as_object()
            .cloned()
            .unwrap_or_default(),
        secrets,
    }
}

#[tokio::test]
async fn create_then_test_an_instance() {
    let f = fixture();
    let view = f
        .service
        .create("test", input("Main", true, Some("s3cret")))
        .await
        .unwrap();
    assert_eq!(view.plugin, "test");
    assert_eq!(
        view.secrets,
        vec![SecretState {
            name: "token".into(),
            set: true
        }]
    );
    assert!(f.service.registry().instance(&view.id).is_some());
    let status = f.service.test(&view.id).await.unwrap();
    assert!(status.healthy);
    let statuses = f.service.statuses().await.unwrap();
    assert!(statuses[0].last.as_ref().unwrap().status.healthy);
}

#[tokio::test]
async fn views_never_contain_secret_values() {
    let f = fixture();
    let view = f
        .service
        .create("test", input("Main", true, Some("s3cret-value")))
        .await
        .unwrap();
    let listed = f.service.list().await.unwrap();
    let shown = format!("{view:?} {listed:?}");
    assert!(!shown.contains("s3cret-value"), "{shown}");
}

#[tokio::test]
async fn an_update_rebuilds_only_that_instance() {
    let f = fixture();
    let a = f
        .service
        .create("test", input("A", true, Some("t")))
        .await
        .unwrap();
    let b = f
        .service
        .create("test", input("B", true, Some("t")))
        .await
        .unwrap();
    let before_a = f
        .service
        .registry()
        .instance(&a.id)
        .unwrap()
        .instance
        .health;
    let before_b = f
        .service
        .registry()
        .instance(&b.id)
        .unwrap()
        .instance
        .health;
    f.service
        .update(&a.id, input("A2", false, None))
        .await
        .unwrap();
    f.service
        .update(&a.id, input("A3", true, None))
        .await
        .unwrap();
    let after_a = f
        .service
        .registry()
        .instance(&a.id)
        .unwrap()
        .instance
        .health;
    let after_b = f
        .service
        .registry()
        .instance(&b.id)
        .unwrap()
        .instance
        .health;
    assert!(!Arc::ptr_eq(&before_a, &after_a));
    assert!(Arc::ptr_eq(&before_b, &after_b));
    assert!(f.service.test(&a.id).await.unwrap().healthy);
}

#[tokio::test]
async fn an_update_without_secrets_keeps_them_and_null_clears_them() {
    let f = fixture();
    let view = f
        .service
        .create("test", input("A", true, Some("t")))
        .await
        .unwrap();
    let kept = f
        .service
        .update(&view.id, input("A", true, None))
        .await
        .unwrap();
    assert!(kept.secrets[0].set);
    let mut clear = input("A", true, None);
    clear.secrets.insert("token".into(), None);
    let error = f.service.update(&view.id, clear).await.unwrap_err();
    assert_eq!(error.class(), &ErrorClass::Invalid);
    assert_eq!(error.fields()[0].field, "token");
    assert!(f.secrets.is_set(&view.id, "token").await.unwrap());
}

#[tokio::test]
async fn deleting_an_instance_removes_its_secrets_and_its_live_instance() {
    let f = fixture();
    let view = f
        .service
        .create("test", input("A", true, Some("t")))
        .await
        .unwrap();
    f.service.delete(&view.id).await.unwrap();
    assert!(!f.secrets.is_set(&view.id, "token").await.unwrap());
    assert!(f.service.registry().instance(&view.id).is_none());
    assert_eq!(
        f.service.get(&view.id).await.unwrap_err().class(),
        &ErrorClass::NotFound
    );
    f.service.delete(&view.id).await.unwrap();
}

#[tokio::test]
async fn bad_input_is_rejected_field_by_field() {
    let f = fixture();
    let mut bad = input("", true, None);
    bad.settings.insert("healthy".into(), json!("yes"));
    bad.secrets.insert("healthy".into(), Some("x".into()));
    let error = f.service.create("test", bad).await.unwrap_err();
    let mut fields: Vec<&str> = error.fields().iter().map(|e| e.field.as_str()).collect();
    fields.sort_unstable();
    assert_eq!(fields, vec!["healthy", "healthy", "name", "token"]);
    let unknown = f
        .service
        .create("nope", input("A", true, Some("t")))
        .await
        .unwrap_err();
    assert_eq!(unknown.class(), &ErrorClass::NotFound);
}

#[tokio::test]
async fn unsaved_settings_can_be_tested() {
    let f = fixture();
    let settings = json!({ "healthy": false })
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut secrets = HashMap::new();
    secrets.insert("token".to_owned(), "t".to_owned());
    let status = f
        .service
        .test_unsaved("test", settings.clone(), secrets)
        .await
        .unwrap();
    assert!(!status.healthy);
    let missing = f
        .service
        .test_unsaved("test", settings, HashMap::new())
        .await
        .unwrap_err();
    assert_eq!(missing.fields()[0].field, "token");
}

#[tokio::test]
async fn a_disabled_instance_is_not_live_but_can_still_be_tested() {
    let f = fixture();
    let mut disabled = input("A", true, Some("t"));
    disabled.enabled = false;
    let view = f.service.create("test", disabled).await.unwrap();
    assert!(f.service.registry().instance(&view.id).is_none());
    assert!(f.service.test(&view.id).await.unwrap().healthy);
}

#[tokio::test]
async fn every_change_publishes_one_settings_event() {
    let f = fixture();
    let mut events = f.bus.receiver();
    let view = f
        .service
        .create("test", input("A", true, Some("t")))
        .await
        .unwrap();
    f.service
        .update(&view.id, input("B", true, None))
        .await
        .unwrap();
    f.service.delete(&view.id).await.unwrap();
    let mut sections = Vec::new();
    while let Ok(envelope) = events.try_recv() {
        if let DomainEvent::SettingsChanged { section } = &envelope.event {
            sections.push(section.clone());
        }
    }
    assert_eq!(sections, vec![INSTANCES_SECTION; 3]);
}
