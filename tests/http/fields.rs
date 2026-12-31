//! The cases of Authr's `config/additional_fields.rs` that concern requests and
//! responses.

use serde_json::{Map, Value, json};
use uniroute::StatusCode;
use unischema::{
    FieldErrorKind,
    http::{Create, client_input},
};

use crate::app::{App, example_fields, schema, sign_up_with, string};

// -------------------- Requests and Responses --------------------

#[tokio::test]
async fn sign_up_stores_and_returns_additional_fields() {
    let app = App::new(schema(example_fields()));

    // ----- Execute
    let body = sign_up_with(json!({
        "plan": "pro", "locale": "ro", "nickname": "  Al  ", "note": "hidden-value",
    }));
    let answer = app.sign_up(body).await;

    // ----- Verify Response
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert_eq!(
        answer.body["user"],
        json!({
            "name": "Ada", "email": "ada@example.com", "image": null,
            "role": "user", "plan": "pro", "locale": "ro", "nickname": "Al",
        })
    );

    // ----- Verify Stored User
    let user = app.stored().unwrap();
    assert_eq!(user.additional_fields["note"], "hidden-value");
    assert_eq!(user.additional_fields["nickname"], "Al");
}

#[tokio::test]
async fn invalid_fields_are_rejected_with_a_code() {
    let app = App::new(schema(example_fields()));

    // ----- Sign Up
    for (extra, code, field, message) in [
        (json!({}), "FIELD_REQUIRED", "plan", "is required"),
        (
            json!({"plan": null}),
            "FIELD_INVALID",
            "plan",
            "cannot be null",
        ),
        (
            json!({"plan": "gold"}),
            "FIELD_INVALID",
            "plan",
            "must be one of: free, pro",
        ),
        (
            json!({"plan": 1}),
            "FIELD_INVALID",
            "plan",
            "must be a string",
        ),
        (
            json!({"plan": "pro", "nickname": " "}),
            "FIELD_INVALID",
            "nickname",
            "must not be empty",
        ),
        (
            json!({"plan": "pro", "role": "admin"}),
            "FIELD_READ_ONLY",
            "role",
            "cannot be set",
        ),
        (
            json!({"plan": "pro", "other": 1}),
            "FIELD_UNKNOWN",
            "other",
            "is not known",
        ),
        // Fields go by their name, not by their column.
        (
            json!({"plan": "pro", "preferred_locale": "ro"}),
            "FIELD_UNKNOWN",
            "preferred_locale",
            "is not known",
        ),
        // Authr's own fields are not additional ones.
        (
            json!({"plan": "pro", "email_verified": true}),
            "FIELD_UNKNOWN",
            "email_verified",
            "is not known",
        ),
    ] {
        let answer = app.sign_up(sign_up_with(extra)).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{field}");
        assert_eq!(answer.error(), (code, Some(field)));
        assert_eq!(
            answer.body["error"]["message"],
            format!("Field '{field}' {message}")
        );
    }
    assert!(app.stored().is_none());

    // ----- Update User
    app.sign_up(sign_up_with(json!({"plan": "pro"}))).await;
    for (body, code, field) in [
        (json!({"plan": null}), "FIELD_INVALID", "plan"),
        (json!({"plan": "gold"}), "FIELD_INVALID", "plan"),
        (json!({"role": "admin"}), "FIELD_READ_ONLY", "role"),
        (json!({"other": 1}), "FIELD_UNKNOWN", "other"),
    ] {
        let answer = app.update_user(body).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{field}");
        assert_eq!(answer.error(), (code, Some(field)));
    }
}

#[tokio::test]
async fn update_user_writes_only_the_fields_that_were_sent() {
    // ----- Setup
    let app = App::new(schema(example_fields()));
    let extra = json!({"plan": "pro", "locale": "ro", "note": "kept", "image": "a.png"});
    app.sign_up(sign_up_with(extra)).await;

    // ----- Additional Fields
    let answer = app
        .update_user(json!({"locale": null, "plan": "free"}))
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert_eq!(answer.body["user"]["locale"], Value::Null);
    let user = app.stored().unwrap();
    assert_eq!(user.name, "Ada");
    assert_eq!(user.image.as_deref(), Some("a.png"));
    assert_eq!(user.additional_fields["note"], "kept");
    assert_eq!(user.additional_fields["plan"], "free");

    // ----- Typed Fields
    app.update_user(json!({"image": null})).await;
    assert_eq!(app.stored().unwrap().image, None);

    // ----- Nothing
    let answer = app.update_user(json!({})).await;
    assert_eq!(answer.error().0, "NO_FIELDS_TO_UPDATE");
}

/// Every combination of `required`, a default, `input` and `returned`.
#[tokio::test]
async fn every_combination_of_field_settings_behaves_as_declared() {
    for bits in 0..16_u8 {
        // ----- Setup
        let [required, has_default, input, returned] = [1, 2, 4, 8].map(|bit| bits & bit != 0);
        let case =
            format!("required={required} default={has_default} input={input} returned={returned}");
        let mut field = string("extra")
            .with_required(required)
            .with_input(input)
            .with_returned(returned);
        if has_default {
            field = field.with_default_value("default");
        }
        let app = App::new(schema([field]));
        let expected = |stored: Value| returned.then_some(stored);
        let extra = |body: &Value| body["user"].get("extra").cloned();
        let default = if has_default {
            json!("default")
        } else {
            Value::Null
        };

        // ----- A Mistake of the Application
        if required && !has_default && !input {
            let answer = app.sign_up(sign_up_with(json!({}))).await;
            assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR, "{case}");
            assert!(
                answer.body.to_string().contains("nothing can supply it"),
                "{case}"
            );
            continue;
        }

        // ----- Sign-Up Without the Field
        let answer = app.sign_up(sign_up_with(json!({}))).await;
        if required && !has_default {
            assert_eq!(answer.error().0, "FIELD_REQUIRED", "{case}");
        } else {
            assert_eq!(answer.status, StatusCode::OK, "{case}");
            assert_eq!(extra(&answer.body), expected(default), "{case}");
        }
        app.clear();

        // ----- Sign-Up With the Field
        let answer = app.sign_up(sign_up_with(json!({"extra": "sent"}))).await;
        if input {
            assert_eq!(answer.status, StatusCode::OK, "{case}");
            assert_eq!(extra(&answer.body), expected(json!("sent")), "{case}");
        } else {
            assert_eq!(answer.error().0, "FIELD_READ_ONLY", "{case}");
            app.sign_up(sign_up_with(json!({}))).await;
        }

        // ----- Update User
        let answer = app.update_user(json!({"extra": "changed"})).await;
        if input {
            assert_eq!(answer.status, StatusCode::OK, "{case}");
            assert_eq!(extra(&answer.body), expected(json!("changed")), "{case}");
        } else {
            assert_eq!(answer.error().0, "FIELD_READ_ONLY", "{case}");
        }
        let answer = app.update_user(json!({"extra": null})).await;
        assert_eq!(answer.status.is_success(), input && !required, "{case}");
    }
}

// -------------------- Read-Only and Hidden Fields --------------------

#[tokio::test]
async fn a_read_only_role_cannot_be_set() {
    // ----- Setup
    let role = string("role").with_default_value("user").with_input(false);
    let app = App::new(schema([role]));
    app.sign_up(sign_up_with(json!({}))).await;

    // ----- Execute
    let admin = json!({"role": "admin"});
    for key in [
        "role",
        "additional",
        "additionalFields",
        "additional_fields",
    ] {
        let value = if key == "role" {
            json!("admin")
        } else {
            admin.clone()
        };
        let answer = app
            .update_user(json!({"name": "Changed", key: value}))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{key}");
        let answer = app.sign_up(sign_up_with(json!({key: value}))).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{key}");
    }

    // ----- Verify
    let user = app.stored().unwrap();
    assert_eq!(user.name, "Ada");
    assert_eq!(user.additional_fields["role"], "user");
}

#[tokio::test]
async fn hidden_fields_are_in_no_response() {
    let hidden = string("hiddenField")
        .with_default_value("hidden-value")
        .with_returned(false);
    let app = App::new(schema([hidden]));

    let sign_up = app.sign_up(sign_up_with(json!({}))).await;
    let update = app.update_user(json!({"name": "Changed"})).await;

    for answer in [sign_up, update] {
        assert_eq!(answer.status, StatusCode::OK);
        assert!(!answer.body.to_string().contains("hidden"));
    }
    let user = app.stored().unwrap();
    assert_eq!(user.additional_fields["hiddenField"], "hidden-value");
}

// -------------------- Other Sources --------------------

/// Authr fills fields from the profile of an OAuth provider, which is as
/// untrusted as a request.
#[test]
fn values_from_elsewhere_follow_the_same_rules() {
    let schema = schema(example_fields());
    let user = schema.entity("user").unwrap();
    let input = |name: &str, value: &str| {
        client_input::<Create>(user, Map::from_iter([(name.to_owned(), value.into())]))
    };

    // ----- Accepted
    let fields = input("plan", "pro").unwrap();
    assert_eq!(fields["plan"], "pro");
    assert_eq!(fields["role"], "user");

    // ----- Rejected
    for (name, value, field, kind) in [
        ("role", "admin", "role", FieldErrorKind::ReadOnly),
        ("locale", "ro", "plan", FieldErrorKind::Missing),
        ("other", "x", "other", FieldErrorKind::Unknown),
    ] {
        let error = input(name, value).unwrap_err();
        assert_eq!((error.field.as_str(), error.kind), (field, kind));
    }
    assert_eq!(input("plan", "gold").unwrap_err().code(), "FIELD_INVALID");
}
