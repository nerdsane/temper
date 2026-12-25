//! A request to an S3 store is signed as S3 checks it: AWS's own worked examples of Signature Version 4 for S3, whose
//! keys, time and signatures AWS publishes ("Examples: Signature Calculations in AWS Signature Version 4", Amazon S3
//! API Reference), signed by the store's signer give AWS's signatures. Both sign only `host`, `x-amz-content-sha256`
//! and `x-amz-date`, as the signer does, and both carry a query, as a listing of the stores bucket does.

use temper_egress::client::Method;
use temper_egress::sign::StoreKeys;

/// AWS's example keys, in the file form a node is given.
const KEYS: &str = "AKIAIOSFODNN7EXAMPLE\nwJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY\n";
/// 20130524T000000Z, the examples' time, in seconds since 1970.
const MAY_24_2013: u64 = 1_369_353_600;
const HOST: &str = "examplebucket.s3.amazonaws.com";

fn signature_of(path_and_query: &str) -> Option<String> {
    let keys = StoreKeys::of_file(KEYS, "us-east-1")?;
    let headers = keys.headers(Method::Get, (HOST, path_and_query), &[], MAY_24_2013)?;
    let (_, authorization) = headers.into_iter().find(|(name, _)| *name == "authorization")?;
    Some(authorization.split_once("Signature=")?.1.to_owned())
}

#[test]
fn a_listing_is_signed_as_s3_checks_it_whatever_the_order_its_query_is_sent_in() {
    let aws = "34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7";
    assert_eq!(signature_of("/?max-keys=2&prefix=J").as_deref(), Some(aws));
    assert_eq!(signature_of("/?prefix=J&max-keys=2").as_deref(), Some(aws));
}

#[test]
fn a_query_name_with_no_value_is_signed_as_s3_checks_it() {
    assert_eq!(
        signature_of("/?lifecycle").as_deref(),
        Some("fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543")
    );
}
