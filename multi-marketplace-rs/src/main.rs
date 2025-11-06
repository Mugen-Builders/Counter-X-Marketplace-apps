use ethabi::{Address, ParamType, Token, Uint, token};
use json::{object, JsonValue};
use std::env;

#[derive(Debug, Clone, Default)]
pub struct MarketData{
    pub token_id:u128,
    pub token_address:String,
    pub price:u128,
    pub for_sale:bool,
    pub purchase_token_address:String,
}


#[derive(Debug, Clone, Default)]
pub struct Erc721TokenData {
    pub token_id: u128,
    pub token_address: String,
    pub owner_address: String,
}

#[derive(Debug, Clone, Default)]
pub struct Storage {
    pub erc_721_portal_address: String,
    pub erc20_portal_address: String,
    pub erc20_token_to_user_to_balance: std::collections::HashMap<String, std::collections::HashMap<String, u128>>,
    pub erc721_token_to_id_to_owner: std::collections::HashMap<String, std::collections::HashMap<u128, String>>,
    pub user_erc721_token_balance: std::collections::HashMap<String, Vec<Erc721TokenData>>,
    pub erc721_token_to_id_to_market_data: std::collections::HashMap<String, std::collections::HashMap<u128, MarketData>>,
    pub listed_tokens: Vec<MarketData>,
    pub server_addr: String,
    pub client: hyper::Client<hyper::client::HttpConnector>,
}

pub struct Voucher {
    destination: String,
    value: Vec<u8>,
    payload: Vec<u8>,
}

pub struct Notice {
    payload: Vec<u8>,
}

pub struct Report {
    payload: Vec<u8>,
}

impl Voucher {
    fn new(destination: String, value: Vec<u8>, payload: Vec<u8>) -> Self {
        Voucher {
            destination,
            value,
            payload,
        }
    }

    async fn emit_voucher(&self, storage: &Storage) -> Option<bool> {
        let server_addr = env::var("ROLLUP_HTTP_SERVER_URL").expect("ROLLUP_HTTP_SERVER_URL not set");
        let client = hyper::Client::new();
        let hex: String = self.payload
            .iter()
            .map(|byte| format!("{:02x}", byte))
            .collect();

        let response = object! {
            "destination" => format!("{}", self.destination),
            "payload" => format!("0x{}", hex),
            "value" => format!("{:?}", self.value),
        };
        let request = hyper::Request::builder()
        .method(hyper::Method::POST)
        .header(hyper::header::CONTENT_TYPE, "application/json")
        .uri(format!("{}/voucher", storage.server_addr))
        .body(hyper::Body::from(response.dump()))
        .ok()?;
    let response = storage.client.request(request).await;

    match response {
        Ok(_) => {
            println!("Voucher generation successful");
            return Some(true);
        }
        Err(e) => {
            emit_report("Voucher emission failed".into()).await;
            println!("Voucher request failed {}", e);
            None
        }
    }
    }
}

impl Storage {
    fn new(
        erc_721_portal_address: String,
        erc20_portal_address: String,
        server_addr: &str,
        client: hyper::Client<hyper::client::HttpConnector>,
    ) -> Self {

        Storage {
            erc_721_portal_address,
            erc20_portal_address,
            erc20_token_to_user_to_balance: std::collections::HashMap::new(),
            erc721_token_to_id_to_owner: std::collections::HashMap::new(),
            user_erc721_token_balance: std::collections::HashMap::new(),
            erc721_token_to_id_to_market_data: std::collections::HashMap::new(),
            listed_tokens: Vec::new(),
            server_addr: server_addr.to_string(),
            client,
        }
    }

    fn get_erc721_token_owner(&self, token_address: &str, token_id: u128) -> Option<&String> {
        self.erc721_token_to_id_to_owner.get(token_address)?.get(&token_id)
    }

    fn get_erc20_token_balance(&self, token_address: &str, user_address: &str) -> Option<&u128> {
        println!("Getting ERC20 token balance for user: {} and token: {}, res: {:?}", user_address, token_address, self.erc20_token_to_user_to_balance.get(token_address));
        self.erc20_token_to_user_to_balance.get(token_address)?.get(user_address)
    }

    fn list_token_for_sale(&mut self, erc721_token_address: String, price: u128, token_id: u128, purchase_token_address:String) {
        let market_data = MarketData {
            token_address: erc721_token_address.clone(),
            token_id: token_id.clone(),
            price,
            for_sale: true,
            purchase_token_address,
        };

        let token_market_data = self.erc721_token_to_id_to_market_data.entry(erc721_token_address).or_insert(std::collections::HashMap::new()).entry(token_id.clone()).or_insert(market_data.clone());
        *token_market_data = market_data.clone();

        self.listed_tokens.push(market_data);
    }

    fn delist_token(&mut self, token_address: &str, token_id: u128) {
        if let Some(market_data) = self.erc721_token_to_id_to_market_data.get_mut(token_address).unwrap().get_mut(&token_id) {
            market_data.for_sale = false;
        }
        self.listed_tokens.retain(|token| (token.token_address != token_address && token.token_id != token_id));
    }

    fn get_listed_tokens(&self) -> Vec<&MarketData> {
        self.listed_tokens.iter().collect()
    }

    fn get_token_market_data(&self, token_address: &str, token_id: u128) -> Option<MarketData> {
        self.erc721_token_to_id_to_market_data.get(token_address).cloned()?.get(&token_id).cloned()
    }

    fn increase_user_balance(&mut self, user_address: String, token_address: String, amount: u128) {
        let balance = self.erc20_token_to_user_to_balance.entry(token_address).or_insert(std::collections::HashMap::new())
            .entry(user_address).or_insert(0);
        *balance += amount;
    }

    fn deposit_erc721_token(&mut self, user_address: String, token_address: String, token_id: u128) {
        self.erc721_token_to_id_to_owner.entry(token_address.clone() ).or_insert(std::collections::HashMap::new())
            .insert(token_id, user_address.clone());

        let token_data = Erc721TokenData {
            token_id,
            token_address: token_address.clone(),
            owner_address: user_address.clone(),
        };
        self.user_erc721_token_balance.entry(user_address).or_insert(Vec::new())
            .push(token_data);
    }

    pub async fn reduce_user_balance(&mut self, token_address: &str, user_address: &str, amount: u128) -> Result<(), String> {
        if let Some(balance) = self.erc20_token_to_user_to_balance.get_mut(token_address).unwrap().get_mut(user_address) {
            if *balance >= amount {
                *balance -= amount;
                Ok(())
            } else {
                emit_report(format!("User {} has insufficient balance to purchase token", user_address)).await;
                Err(String::from("User has insufficient balance"))
            }
        } else {
            emit_report(format!("User {} Record, not found", user_address)).await;
            Err(String::from("User balance record not found"))
        }
    }

    fn change_erc721_token_owner(&mut self, token_address: &str, token_id: u128, new_owner: String, old_owner: String) {
       if let Some(owner) =  self.erc721_token_to_id_to_owner.get_mut(token_address).unwrap().get_mut(&token_id) {
            *owner = new_owner.clone();
       }

        if let Some(tokens) = self.user_erc721_token_balance.get_mut(&new_owner) {
            tokens.push(Erc721TokenData {
                token_id,
                token_address: token_address.to_string(),
                owner_address: new_owner,
            });
        }

        if let Some(tokens) = self.user_erc721_token_balance.get_mut(&old_owner) {
            tokens.retain(|token| !(token.token_address == token_address && token.token_id == token_id));
        }
    }

    async fn purchase_erc721_token(&mut self, buyer_address: &str, erc721_token_address: &str, token_id: u128) -> Result<(), String> {
        if let Some(market_data) = self.clone().erc721_token_to_id_to_market_data.get_mut(erc721_token_address).unwrap().get_mut(&token_id) {
            let purchase_token_address = market_data.purchase_token_address.clone();
            if market_data.for_sale {
                self.reduce_user_balance(&purchase_token_address, buyer_address, market_data.price as u128).await?;
                if let Some(owner) = self.get_erc721_token_owner(erc721_token_address, token_id) {
                    self.increase_user_balance(owner.clone(), market_data.clone().purchase_token_address, market_data.price as u128);
                } else {
                    emit_report(format!("Token owner for token {} with id {} not found", erc721_token_address, token_id)).await;
                    return Err("Token owner not found".to_string());
                }
                self.delist_token(erc721_token_address, token_id);
                self.change_erc721_token_owner(erc721_token_address, token_id,  buyer_address.to_string(), self.get_erc721_token_owner(erc721_token_address, token_id).unwrap().to_string());
                Ok(())
            } else {
                emit_report(format!("Token {} with id {} is not for sale", erc721_token_address, token_id)).await;
                Err("Token is not for sale".to_string())
            }
        } else {
            emit_report(format!("Token {} with id {} not found", erc721_token_address, token_id)).await;
            Err("Token not found".to_string())
        }
    }
}

async fn pre_list_token_checks(token_address: String, token_id: u128, caller_address: String, storage: Storage) {
    match storage.get_erc721_token_owner(&token_address.to_lowercase(), token_id) {
        Some(owner) => {
            if *owner != caller_address {
                emit_report("Only the token owner can list the token for sale".into()).await;
            }
        }
        _ => {emit_report("Token Not Found".into()).await;}
    }

    if let Some(market_data) = storage.get_token_market_data(&token_address.to_lowercase(), token_id) {
        if market_data.for_sale {
            emit_report("Token is already listed for sale".into()).await;
        }
    } else {
        return;  
    }
}

async fn pre_purchase_token_checks(token_address: String, token_id: u128, buyer_address: String, purchase_token_address_: String, storage: Storage) {
    match storage.get_erc721_token_owner(&token_address, token_id.clone()) {
        Some(owner) => {
            if *owner == buyer_address {
                emit_report("Token owner cannot purchase their own token".into()).await;
            }
        }
        _ =>{ emit_report("Token Not Found".into()).await;}
    }

    if let Some(market_data) = storage.get_token_market_data(&token_address, token_id) {
        if !market_data.for_sale {
            emit_report("Token is not for sale".into()).await;
        }
        if let Some(purchase_token_address) = market_data.purchase_token_address.clone().into() {
            if purchase_token_address.to_lowercase() != purchase_token_address_.to_lowercase() {
                emit_report("Token can only be purchased with the specified ERC20 token".into()).await;
            }
        }
        if let Some(buyer_balance) = storage.get_erc20_token_balance(&purchase_token_address_.to_lowercase(), &buyer_address) {
            if *buyer_balance < market_data.price as u128 {
                emit_report("Buyer has insufficient balance to purchase the token".into()).await;
            }
        } else {
            emit_report("Buyer has no balance record".into()).await;
        }
    } else {
        emit_report("Token Not Found".into()).await;
    }
}

async fn pre_withdraw_token_checks(token_address: String, token_id: u128, owner_address: String, storage: Storage) {
    match storage.get_erc721_token_owner(&token_address.to_lowercase(), token_id) {
        Some(owner) => {
            if *owner != owner_address {
                emit_report("Only the token owner can withdraw the token".into()).await;
            }
        }
        _ => {emit_report("Token Not Found".into()).await;}
    }

    if let Some(market_data) = storage.get_token_market_data(&token_address.to_lowercase(), token_id) {
        if market_data.for_sale {
            emit_report("Cannot withdraw a token that is listed for sale".into()).await;
        }
    }
}

pub fn token_deposit_parse(payload: &str) -> Result<(String, String, u128), String> {
    let hexstr = payload.strip_prefix("0x").unwrap_or(payload);
    let bytes = hex::decode(hexstr).map_err(|e| format!("hex decode error: {}", e))?;
    if bytes.len() < 20 + 20 + 32 {
        return Err(format!("payload too short: {} bytes", bytes.len()));
    }
    let token = &bytes[0..20];
    let receiver = &bytes[20..40];
    let amount_be = &bytes[40..72];

    if amount_be[..16].iter().any(|&b| b != 0) {
        return Err("amount too large for u128".into());
    }
    let mut lo = [0u8; 16];
    lo.copy_from_slice(&amount_be[16..]);
    let amount = u128::from_be_bytes(lo);

    Ok((
        format!("0x{}", hex::encode(token)),
        format!("0x{}", hex::encode(receiver)),
        amount,
    ))
}


fn hex_to_string(hex: &str) -> Result<String, Box<dyn std::error::Error>> {
    let hexstr = hex.strip_prefix("0x").unwrap_or(hex);
    let bytes = hex::decode(hexstr).map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
    let s = String::from_utf8(bytes).map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
    Ok(s)
}

fn try_fix_json_like(s: &str) -> String {
    let mut fixed = s.to_string();

    // Add quotes around keys (rudimentary repair)
    fixed = fixed.replace("{", "{\"");
    fixed = fixed.replace(": ", "\":\"");
    fixed = fixed.replace(", ", "\", \"");
    fixed = fixed.replace("}", "\"}");

    fixed
}

async fn handle_list_token(caller_address: String, user_input: JsonValue, storage: &mut Storage) {
    let erc721_token_address = extract_field(&user_input, "erc721_token_address").await.unwrap().to_lowercase();
    let purchase_token_address = extract_field(&user_input, "purchase_token_address").await.unwrap().to_lowercase();
    let token_id = extract_field(&user_input, "token_id").await.unwrap();
    let price_str = extract_field(&user_input, "price").await.unwrap();
    let token_id: u128 = token_id.parse().unwrap();
    let price: u128 = price_str.parse().unwrap();

    pre_list_token_checks(erc721_token_address.clone(), token_id, caller_address.to_lowercase(), storage.clone()).await;
    storage.list_token_for_sale(erc721_token_address, price, token_id, purchase_token_address);
    println!("Token listed for sale successfully");
}

// "{"erc721_token_address": "0xBa46623aD94AB45850c4ecbA9555D26328917c3B", "purchase_token_address": "0xfbdb734ef6a23ad76863cba6f10d0c5cbbd8342c", "token_id": "1", "price": "100000000000000000000", "method": "list_token"}"

// "{"token_address": "0xBa46623aD94AB45850c4ecbA9555D26328917c3B", "purchase_token_address": "0xfbdb734ef6a23ad76863cba6f10d0c5cbbd8342c", "token_id": "7", "method": "purchase_token"}"
async fn handle_purchase_token(caller_address: String, user_input: JsonValue, storage: &mut Storage) {
    let erc721_token_address = extract_field(&user_input, "token_address").await.unwrap().to_lowercase();
    let purchase_token_address = extract_field(&user_input, "purchase_token_address").await.unwrap().to_lowercase();
    let token_id: u128 = extract_field(&user_input, "token_id").await.unwrap().parse().unwrap();

    pre_purchase_token_checks(erc721_token_address.clone(), token_id, caller_address.clone().to_lowercase(),  purchase_token_address, storage.clone()).await;
    match storage.purchase_erc721_token(&caller_address, &erc721_token_address, token_id).await {
        Ok(_) => println!("Token purchased successfully"),
        Err(e) => {emit_report("Failed to purchase token".into()).await; println!("Failed to purchase token: {}", e);}
    }
}

fn handle_erc20_deposit(depositor_address: String, amount_deposited: u128, token_address: String, storage: &mut Storage) {
    storage.increase_user_balance(depositor_address, token_address, amount_deposited);
    println!("Token deposit processed successfully");
}
fn handle_erc721_deposit(depositor_address: String, token_id: u128, token_address: String, storage: &mut Storage) {
    storage.deposit_erc721_token(depositor_address,  token_address, token_id);
    println!("Token deposit processed successfully");
}

async fn handle_withdraw_token(buyer_address: String,user_input: JsonValue, storage: &mut Storage) {
    let token_address = extract_field(&user_input, "token_address").await.unwrap().to_lowercase();
    let token_id: u128 = extract_field(&user_input, "token_id").await.unwrap().parse().unwrap();

    pre_withdraw_token_checks(token_address.clone(), token_id, buyer_address.clone(), storage.clone()).await;
    // Logic to withdraw the token would go here
    println!("Token withdrawn successfully");
}

async fn extract_field(
    json: &JsonValue,
    field: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    match json[field].as_str() {
        Some(value) => Ok(value.to_string()),
        None => {emit_report(format!("Missing or invalid {} field in payload", field).into()).await; Err(format!("Missing or invalid {} field in payload", field).into())},
    }
}

async fn emit_report( payload: String) -> Option<bool> {
    // convert the provided string payload to hex (strip optional "0x" prefix if present)
    let hex_string = {
        let s = payload.strip_prefix("0x").unwrap_or(payload.as_str());
        hex::encode(s.as_bytes())
    };

    let server_addr = env::var("ROLLUP_HTTP_SERVER_URL").expect("ROLLUP_HTTP_SERVER_URL not set");
    let client = hyper::Client::new();

    let response = object! {
        "payload" => format!("0x{}", hex_string),
    };
    let request = hyper::Request::builder()
    .method(hyper::Method::POST)
    .header(hyper::header::CONTENT_TYPE, "application/json")
    .uri(format!("{}/report", server_addr))
    .body(hyper::Body::from(response.dump()))
    .ok()?;

    let response = client.request(request).await;

    match response {
        Ok(_) => {
            println!("Report generation successful");
            return Some(true);
        }
        Err(e) => {
            println!("Report request failed {}", e);
            None
        }
    }
}


async fn emit_notice( payload: String) -> Option<bool> {
    // convert the provided string payload to hex (strip optional "0x" prefix if present)
    let hex_string = {
        let s = payload.strip_prefix("0x").unwrap_or(payload.as_str());
        hex::encode(s.as_bytes())
    };

    let server_addr = env::var("ROLLUP_HTTP_SERVER_URL").expect("ROLLUP_HTTP_SERVER_URL not set");
    let client = hyper::Client::new();

    let response = object! {
        "payload" => format!("0x{}", hex_string),
    };
    let request = hyper::Request::builder()
    .method(hyper::Method::POST)
    .header(hyper::header::CONTENT_TYPE, "application/json")
    .uri(format!("{}/notice", server_addr))
    .body(hyper::Body::from(response.dump()))
    .ok()?;

    let response = client.request(request).await;

    match response {
        Ok(_) => {
            println!("Notice generation successful");
            return Some(true);
        }
        Err(e) => {
            println!("Notice request failed {}", e);
            None
        }
    }
}

pub async fn handle_advance(
    _client: &hyper::Client<hyper::client::HttpConnector>,
    _server_addr: &str,
    request: JsonValue,
    storage: &mut Storage
) -> Result<&'static str, Box<dyn std::error::Error>> {
    println!("Received advance request data {}", &request);
    let _payload = request["data"]["payload"]
        .as_str()
        .ok_or("Missing payload")?;

    let sender = request["data"]["metadata"]["msg_sender"]
        .as_str()
        .ok_or("Missing msg_sender in metadata")?
        .to_string();
    
    match sender.as_str() {
       s if s.to_lowercase() == storage.erc20_portal_address.as_str().to_lowercase() => {
            println!("Deposit detected from portal: {}", sender);
            let (deposited_token, receiver_address, amount) = token_deposit_parse(&_payload)?;
            println!("Deposited token: {}, Receiver: {}, Amount: {}", deposited_token, receiver_address, amount);
            handle_erc20_deposit(receiver_address.to_string().to_lowercase(), amount, deposited_token.to_string().to_lowercase(), storage);
        },
        s if s.to_lowercase() == storage.erc_721_portal_address.as_str().to_lowercase() => {
            println!("Deposit detected from portal: {}", sender);
            let (deposited_token, receiver_address, token_id) = token_deposit_parse(&_payload)?;
            println!("Deposited token: {}, Receiver: {}, Token ID: {}", deposited_token, receiver_address, token_id);
            handle_erc721_deposit(receiver_address.to_string().to_lowercase(), token_id, deposited_token.to_string().to_lowercase(), storage);
        },
        _ => {
            let payload_str = hex_to_string(_payload)?;
            println!("Decoded payload: {}", payload_str);
            println!("Message sender: {}", sender);

            let payload_json ;

            match json::parse(&payload_str) {
                Err(_) => {
                    let fixed_payload = try_fix_json_like(&payload_str);
                    match json::parse(&fixed_payload) {
                        Err(_) =>  panic!("Failed to parse decoded payload as JSON even after attempting to fix it"),
                        Ok(val) => payload_json = val,
                    };
                }
                Ok(val) => payload_json = val
            };
            
            if !payload_json.is_object() {
                emit_report("Decoded payload is not a JSON object".into()).await;
                return Err("Decoded payload is not a JSON object".into());
            }

            if let Some(method_str) = payload_json["method"].as_str() {
                match method_str {
                    "list_token" => { handle_list_token(sender.to_lowercase(), payload_json.clone(), storage).await; },
                    "purchase_token" => {handle_purchase_token(sender.to_lowercase(), payload_json.clone(), storage).await; },
                    "withdraw_token" => { handle_withdraw_token(sender.to_lowercase(), payload_json.clone(), storage).await;},
                    _ => {emit_report("Unknown method in payload".into()).await; return Err("Unknown method in payload".into())},
                }
            } else {
                emit_report("Missing or invalid method field in payload".into()).await;
                return Err("Missing or invalid method field in payload".into());
            }
        }
    }


    Ok("accept")
}

pub async fn handle_inspect(
    _client: &hyper::Client<hyper::client::HttpConnector>,
    _server_addr: &str,
    request: JsonValue,
    storage: &mut Storage
) -> Result<&'static str, Box<dyn std::error::Error>> {
    println!("Received inspect request data {}", &request);
    let _payload = request["data"]["payload"]
        .as_str()
        .ok_or("Missing payload")?;
    // TODO: add application logic here
    Ok("accept")
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = hyper::Client::new();
    let server_addr = env::var("ROLLUP_HTTP_SERVER_URL")?;

    let erc_721_portal_address = String::from("0xc700d52F5290e978e9CAe7D1E092935263b60051");
    let erc20_portal_address = String::from("0xc700D6aDd016eECd59d989C028214Eaa0fCC0051");

    let mut storage = Storage::new(erc_721_portal_address, erc20_portal_address, server_addr.as_str(), client.clone());

    let mut status = "accept";
    loop {
        println!("Sending finish");
        let response = object! {"status" => status};
        let request = hyper::Request::builder()
            .method(hyper::Method::POST)
            .header(hyper::header::CONTENT_TYPE, "application/json")
            .uri(format!("{}/finish", &server_addr))
            .body(hyper::Body::from(response.dump()))?;
        let response = client.request(request).await?;
        println!("Received finish status {}", response.status());

        if response.status() == hyper::StatusCode::ACCEPTED {
            println!("No pending rollup request, trying again");
        } else {
            let body = hyper::body::to_bytes(response).await?;
            let utf = std::str::from_utf8(&body)?;
            let req = json::parse(utf)?;

            let request_type = req["request_type"]
                .as_str()
                .ok_or("request_type is not a string")?;
            status = match request_type {
                "advance_state" => handle_advance(&client, &server_addr[..], req, &mut storage).await?,
                "inspect_state" => handle_inspect(&client, &server_addr[..], req, &mut storage).await?,
                &_ => {
                    eprintln!("Unknown request type");
                    "reject"
                }
            };
        }
    }
}
