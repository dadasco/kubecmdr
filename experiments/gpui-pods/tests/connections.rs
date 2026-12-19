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

#[test]
fn profile_actions_use_displayed_identifiers_and_require_confirmation() {
    let caps = json!({"mode":"localWeb","providers":["adc","google"]});
    let mut page = Connections::new(
        &caps,
        &sources(),
        &json!({"adc":{"id":"adc-source","label":"fixture.json"}}),
    );
    assert_eq!(
        page.adc.as_ref().unwrap().command,
        json!({"type":"activateAdc","source":"adc-source"})
    );
    assert!(page.confirm_forget("a").is_none());
    page.request_forget("b");
    assert_eq!(
        page.confirm_forget("b"),
        Some(json!({"type":"forget","account":"b"}))
    );
    assert!(page.confirm_forget("b").is_none());
    page.request_forget("a");
    page.cancel_forget();
    assert!(page.confirm_forget("a").is_none());
    page.request_forget("absent");
    assert!(page.confirm_forget("absent").is_none());
    let mut hosted = Connections::new(
        &json!({"mode":"hosted"}),
        &sources(),
        &json!({"adc":{"id":"s","label":"example"}}),
    );
    assert!(hosted.adc.is_none());
    hosted.request_forget("a");
    assert!(hosted.confirm_forget("a").is_none());
}

#[test]
fn oidc_choice_uses_revision_and_allows_only_valid_transitions() {
    use gpui_pods::live_protocol::connections::Sharing;
    let mut info =
        json!({"type":"oidcInfo","state":"ready","share":false,"eligible":false,"revision":7});
    let private = Sharing::parse(&info).unwrap();
    assert!(private.toggle("s").is_none());
    info["share"] = json!(true);
    assert_eq!(
        Sharing::parse(&info).unwrap().toggle("s"),
        Some(json!({"type":"oidcSet","source":"s","expected":7,"share":false}))
    );
    info["state"] = json!("none");
    assert!(Sharing::parse(&info).is_none());
    info["state"] = json!("ready");
    info["eligible"] = json!(true);
    info["share"] = json!(false);
    assert_eq!(
        Sharing::parse(&info).unwrap().toggle("s").unwrap()["share"],
        true
    );
    info["revision"] = json!(null);
    assert!(Sharing::parse(&info).is_none());
}

#[test]
fn filtering_out_the_selected_provider_cancels_removal() {
    let mut result = sources();
    result["accounts"][1]["label"] = json!("Team");
    let mut page = Connections::new(&json!({"mode":"desktop"}), &result, &json!({}));
    page.request_forget("a");
    page.filter_confirmation("team");
    assert_eq!(page.forgetting(), Some("a"));
    page.filter_confirmation("adc");
    assert!(page.forgetting().is_none());
    assert!(page.confirm_forget("a").is_none());
}

use gpui_pods::live_protocol::recovery::{Action, Recovery, WatchState};

#[test]
fn recovery_never_substitutes_a_same_named_context_or_starts_without_a_snapshot() {
    let choice = gpui_pods::live_protocol::connections::sources(&sources())[1].contexts[0]
        .choice
        .clone();
    let mut info = json!({"type":"oidcInfo","state":"login","issuer":"https://login.example"});
    let recovery = Recovery::new(&choice, &info, "oidcLogin").unwrap();
    assert_eq!(recovery.action(), None);
    info["snapshot"] = json!("binding");
    let recovery = Recovery::new(&choice, &info, "").unwrap();
    assert_eq!(recovery.action(), Some(Action::SignIn));
    assert_eq!(
        recovery.command(),
        Some(json!({
            "type":"oidcBegin","source":"two","context":"sample","snapshot":"binding"
        }))
    );
    let mut google = choice.clone();
    google.command["selection"]["type"] = json!("google");
    assert!(Recovery::new(&google, &info, "oidcLogin").is_none());
    assert!(Recovery::new(&choice, &json!(null), "denied").is_none());
}

#[test]
fn temporary_errors_retry_the_connection_and_unsaved_grants_only_retry_storage() {
    let choice = gpui_pods::live_protocol::connections::sources(&sources())[0].contexts[0]
        .choice
        .clone();
    let info = json!({"type":"oidcInfo","state":"login","snapshot":"one","issuer":"https://login.example"});
    let mut r = Recovery::new(&choice, &info, "oidcTemporary").unwrap();
    assert_eq!(r.action(), Some(Action::Retry));
    assert!(r.command().is_none());
    r.failed("oidcUnsaved");
    assert_eq!(r.action(), Some(Action::Save));
    assert_eq!(
        r.command(),
        Some(json!({"type":"oidcRetrySave","source":"one","context":"sample"}))
    );
    r.failed("oidcUnsaved");
    assert!(!r.error.is_empty());
    assert_eq!(
        Recovery::new(&choice, &json!(null), "oidcUnsaved")
            .unwrap()
            .action(),
        Some(Action::Save)
    );
}

#[test]
fn passive_oidc_checks_prioritize_revocation_and_remember_observed_bindings() {
    let mut observed = false;
    let mut info = json!({"type":"oidcInfo","state":"none","revoked":false});
    assert_eq!(WatchState::check(&info, &mut observed), WatchState::Healthy);
    info["state"] = json!("login");
    assert_eq!(
        WatchState::check(&info, &mut observed),
        WatchState::Attention
    );
    info["revoked"] = json!(true);
    assert_eq!(WatchState::check(&info, &mut observed), WatchState::Revoked);
    info["revoked"] = json!(false);
    info["state"] = json!("noRefresh");
    assert_eq!(
        WatchState::check(&info, &mut observed),
        WatchState::NoRefresh
    );
    info["state"] = json!("none");
    assert_eq!(WatchState::check(&info, &mut observed), WatchState::Revoked);
    assert_eq!(
        WatchState::check(&json!(null), &mut observed),
        WatchState::Invalid
    );
}
