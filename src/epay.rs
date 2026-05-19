use std::collections::HashMap;

use crate::store::Order;

pub const SIGN_TYPE: &str = "MD5";
pub const TRADE_SUCCESS: &str = "TRADE_SUCCESS";
pub const WAIT_BUYER_PAY: &str = "WAIT_BUYER_PAY";

pub fn sign(params: &HashMap<String, String>, key: &str) -> String {
    let base = signing_string(params);
    format!("{:x}", md5::compute(format!("{base}{key}")))
}

pub fn verify(params: &HashMap<String, String>, key: &str) -> bool {
    let Some(actual) = params.get("sign") else {
        return false;
    };

    actual.eq_ignore_ascii_case(&sign(params, key))
}

pub fn attach_signature(params: &mut HashMap<String, String>, key: &str) {
    params.insert("sign".to_string(), String::new());
    params.insert("sign_type".to_string(), SIGN_TYPE.to_string());
    let signature = sign(params, key);
    params.insert("sign".to_string(), signature);
}

pub fn callback_params(order: &Order, key: &str) -> HashMap<String, String> {
    let mut params = HashMap::from([
        ("pid".to_string(), order.pid.clone()),
        ("type".to_string(), order.payment_type.clone()),
        ("trade_no".to_string(), order.trade_no.clone()),
        ("out_trade_no".to_string(), order.out_trade_no.clone()),
        ("name".to_string(), order.name.clone()),
        ("money".to_string(), order.money.clone()),
        ("trade_status".to_string(), TRADE_SUCCESS.to_string()),
    ]);
    attach_signature(&mut params, key);
    params
}

pub fn merchant_status(order_status: &str) -> &'static str {
    if order_status == "success" {
        TRADE_SUCCESS
    } else {
        WAIT_BUYER_PAY
    }
}

pub fn signing_string(params: &HashMap<String, String>) -> String {
    let mut pairs = params
        .iter()
        .filter(|(name, value)| {
            let name = name.as_str();
            name != "sign" && name != "sign_type" && !value.is_empty()
        })
        .collect::<Vec<_>>();

    pairs.sort_by(|(left, _), (right, _)| left.cmp(right));

    pairs
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_like_go_epay_client() {
        let params = HashMap::from([
            ("pid".to_string(), "1000".to_string()),
            ("type".to_string(), "wxpay".to_string()),
            ("out_trade_no".to_string(), "8412317576584121".to_string()),
            (
                "notify_url".to_string(),
                "http://localhost:8080/verify".to_string(),
            ),
            (
                "return_url".to_string(),
                "http://localhost:8080/verify".to_string(),
            ),
            ("name".to_string(), "test".to_string()),
            ("money".to_string(), "0.01".to_string()),
            ("device".to_string(), "pc".to_string()),
            ("sign_type".to_string(), SIGN_TYPE.to_string()),
            ("sign".to_string(), String::new()),
        ]);

        assert_eq!(
            signing_string(&params),
            "device=pc&money=0.01&name=test&notify_url=http://localhost:8080/verify&out_trade_no=8412317576584121&pid=1000&return_url=http://localhost:8080/verify&type=wxpay"
        );
        assert_eq!(sign(&params, "KEY"), "c71ac5ac24d9e367aae80a1f5dd3ce90");
    }
}
