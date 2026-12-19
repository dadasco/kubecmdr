use gpui_pods::live_protocol::connections::{Connections, Provider};
use serde_json::json;

fn sources() -> serde_json::Value {
    json!({"type":"sources","sources":[
        {"id":"one","label":"sandbox","contexts":[{"name":"sample","namespace":"default"}]},
        {"id":"two","label":"team","contexts":[{"name":"sample","namespace":"api"}]},
        {"id":"empty","label":"empty","contexts":[]}
    ],"accounts":[{"label":"Team","id":"a","provider":"google"},{"label":"Work","id":"b","provider":"adc"}]})
}
#[test]
fn separate_sources_preserve_identity_and_saved_endpoints() {
    let kube = json!({"type":"local","source":"two","context":"sample"});
    let gke = json!({"type":"google","account":"a","project":"proj","location":"region","cluster":"api","endpoint":"dns"});
    let local =
        json!({"saved":[{"label":"Development","selection":kube},{"label":"api","selection":gke}]});
    let caps = json!({"mode":"localWeb","providers":["adc","kubeconfig","google"]});
    let page = Connections::new(&caps, &sources(), &local);
    assert_eq!(
        page.providers,
        [Provider::Google, Provider::Adc, Provider::Kubeconfig]
    );
    assert_eq!(page.saved[0].detail, "team · sample");
    assert_eq!(page.saved[1].detail, "Team · proj / region / DNS");
    assert_eq!(page.saved[1].choice.command["selection"], gke);
    assert_eq!(
        page.sources[1].contexts[0].choice.command["selection"],
        kube
    );
    assert_eq!(page.sources[1].contexts[0].detail, "api");
    assert!(page.sources[2].contexts.is_empty());
    assert_eq!(page.accounts[1].detail, "ADC");
    assert_eq!(
        page.accounts[0].choice.command,
        json!({"type":"projects","account":"a"})
    );
}
#[test]
fn hosted_page_only_exposes_google_accounts() {
    let caps = json!({"mode":"hosted","providers":["adc","kubeconfig","google"]});
    let page = Connections::new(
        &caps,
        &sources(),
        &json!({"saved":[{"label":"team","selection":{}}]}),
    );
    assert!(page.sources.is_empty() && page.providers.is_empty() && page.saved.is_empty());
    assert_eq!(page.accounts.len(), 1);
    assert_eq!(page.accounts[0].title, "Team");
}
#[test]
fn desktop_respects_available_providers() {
    let page = Connections::new(
        &json!({"mode":"desktop","providers":["kubeconfig"]}),
        &sources(),
        &json!({}),
    );
    assert_eq!(page.providers, [Provider::Kubeconfig]);
    assert_eq!(page.sources[0].contexts[0].choice.label, "sample · sandbox");
}
