use rtb::{BidRequest, bid_request::imp::Ext, extensions::ExtWithCustom};

fn decode(body: &str) -> serde_json::Result<BidRequest> {
    let actual = serde_json::from_str::<BidRequest>(body);
    #[cfg(feature = "simd-json")]
    {
        let simd = simd_json::from_slice::<BidRequest>(&mut body.as_bytes().to_vec());
        assert_eq!(simd.ok().as_ref(), actual.as_ref().ok(), "{body}");
    }
    actual
}

#[test]
fn impression_extensions_match_the_generic_reader() {
    for object in [
        r#"{}"#,
        r#"{"gpid":"abc","intrinsic":1,"tid":"tag","skadn":{},"igs":{},"custom":{"array":[null,false,18446744073709551615]}}"#,
        r#"{"skadn":null,"skadn":{},"x":1,"x":2}"#,
        r#"{"tid":"a","tid":"b"}"#,
        r#"{"igs":{},"igs":null}"#,
        r#"{"intrinsic":2}"#,
        r#"{"gpid":null}"#,
        r#"[]"#,
    ] {
        let expected = serde_json::from_str::<ExtWithCustom<Ext>>(object);
        let body = format!(r#"{{"imp":[{{"ext":{object}}}]}}"#);
        let actual = decode(&body);
        assert_eq!(actual.is_ok(), expected.is_ok(), "{object}");
        if let (Ok(req), Ok(ext)) = (actual, expected) {
            assert_eq!(req.imp[0].ext.as_ref(), Some(&ext), "{object}");
        }
    }
}

#[test]
fn generated_numbers_keep_pbjson_acceptance_and_values() {
    for token in [
        "42",
        "-1",
        "2147483647",
        "2147483648",
        "18446744073709551615",
        "1.5",
        "1e3",
        r#""123""#,
        r#""-3.5""#,
        r#""1e2""#,
        "null",
        "false",
        "[]",
        "{}",
        r#""bad""#,
    ] {
        let body = format!(r#"{{"tmax":{token}}}"#);
        let old = serde_json::from_str::<pbjson::private::NumberDeserialize<i32>>(token)
            .ok()
            .map(|n| n.0);
        assert_eq!(decode(&body).ok().map(|r| r.tmax), old, "{token}");
        let body = format!(r#"{{"imp":[{{"bidfloor":{token}}}]}}"#);
        let old = serde_json::from_str::<pbjson::private::NumberDeserialize<f64>>(token)
            .ok()
            .map(|n| n.0);
        assert_eq!(
            decode(&body).ok().map(|r| r.imp[0].bidfloor),
            old,
            "{token}"
        );
    }
}
