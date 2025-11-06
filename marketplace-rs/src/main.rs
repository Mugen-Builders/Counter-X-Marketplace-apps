use json::{object, JsonValue};
use std::env;
use ethers_core::abi::{encode, Token};
use ethers_core::utils::id;
use hex;
use serde::Serialize;

#[derive(Debug, Clone, Default)]
pub struct MarketData {
    pub erc721_token_price: u128,
    pub token_id: u128,
    pub for_sale: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Storage {
    pub erc721_portal_address: String,
    pub erc20_portal_address: String,
    pub erc721_token: String,
    pub erc20_token: String,
    pub app_address: String,
    pub listed_tokens: Vec<u128>,
    pub erc721_token_to_market_data: std::collections::HashMap<u128, MarketData>,

    pub users_erc20_token_balance: std::collections::HashMap<String, u128>,
    pub user_erc721_token_balance: std::collections::HashMap<String, Vec<u128>>,
    pub erc721_id_to_owner_address: std::collections::HashMap<u128, String>,
}

impl Storage {
    fn new (
        erc721_portal_address: String,
        erc20_portal_address: String,
        erc721_token: String,
        erc20_token: String,
    ) -> Self {
        Storage{
            erc20_portal_address,
            erc721_portal_address,
            erc20_token,
            erc721_token,
            app_address: "0x0000000000000000000000000000000000000000".to_string(),
            listed_tokens: Vec::new(),
            erc721_token_to_market_data: std::collections::HashMap::new(),
            user_erc721_token_balance: std::collections::HashMap::new(),
            users_erc20_token_balance: std::collections::HashMap::new(),
            erc721_id_to_owner_address: std::collections::HashMap::new(),
        }
    }

    fn get_listed_tokens(&self) -> Vec<&u128> {
        self.listed_tokens.iter().collect()
    }

    fn get_user_erc721_token_balance(&self, user_address: String) -> Option<&Vec<u128>> {
        println!("Getting nft token balance");
       self.user_erc721_token_balance.get(&user_address)
    }

    fn get_erc721_token_owner(&self, token_id: u128) -> Option<&String> {
        println!("Getting nft token owner");
        self.erc721_id_to_owner_address.get(&token_id)
    }

    fn get_user_erc20_token_balance(&self, user_address: &str) -> Option<&u128> {
        println!("Getting ERC20 token balance for user: {}", user_address);
        self.users_erc20_token_balance.get(user_address)
    }

    fn get_token_market_data(&self, token_id: u128) -> Option<MarketData> {
        self.erc721_token_to_market_data.get(&token_id).cloned()
    }

    fn increase_user_balance(&mut self, user_address: String, amount: u128) {
        let balance = self.users_erc20_token_balance.entry(user_address).or_insert(0);
        *balance += amount;
    }

    fn deposit_erc721_token(&mut self, user_address: String, token_id: u128) {
        let zero_address = "0x0000000000000000000000000000000000000000".to_string();
        let previous_owner = self.get_erc721_token_owner(token_id).unwrap();
        if *previous_owner == zero_address {
            self.change_erc721_token_owner(token_id, user_address, zero_address);
        } else {
            self.erc721_id_to_owner_address.insert(token_id, user_address.to_lowercase());
            self.user_erc721_token_balance
            .entry(user_address)
            .or_insert_with(Vec::new)
            .push(token_id);
        }
    }

    fn list_token_for_sale(&mut self, price: u128, token_id: u128) {
        let market_data = MarketData {
            token_id: token_id.clone(),
            erc721_token_price: price,
            for_sale: true,
        };

        let token_market_data = self.erc721_token_to_market_data.entry(token_id).or_insert(market_data.clone());
        *token_market_data = market_data.clone();

        self.listed_tokens.push(token_id);
    }

    fn delist_token(&mut self, token_id: u128) {
        if let Some(market_data) = self.erc721_token_to_market_data.get_mut(&token_id) {
            market_data.for_sale = false;
        }
        self.listed_tokens.retain(|token| (*token != token_id));
    }

    pub async fn reduce_user_balance(&mut self, user_address: &str, amount: u128) -> Result<(), String> {
        if let Some(balance) = self.users_erc20_token_balance.get_mut(user_address){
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

    fn change_erc721_token_owner(&mut self, token_id: u128, new_owner: String, old_owner: String) {
       if let Some(owner) =  self.erc721_id_to_owner_address.get_mut(&token_id) {
            *owner = new_owner.clone();
       }

        if let Some(tokens) = self.user_erc721_token_balance.get_mut(&new_owner) {
            tokens.push(token_id);
        }

        if let Some(tokens) = self.user_erc721_token_balance.get_mut(&old_owner) {
            tokens.retain(|token| !(*token == token_id));
        }
    }

    async fn purchase_erc721_token(&mut self, buyer_address: &str, token_id: u128) -> Result<(), String> {
        if let Some(market_data) = self.clone().erc721_token_to_market_data.get_mut(&token_id) {
            if market_data.for_sale {
                self.reduce_user_balance( buyer_address, market_data.erc721_token_price as u128).await?;
                if let Some(owner) = self.get_erc721_token_owner( token_id) {
                    self.increase_user_balance(owner.clone(), market_data.erc721_token_price as u128);
                } else {
                    emit_report(format!("Token owner for token with id {} not found", token_id)).await;
                    return Err("Token owner not found".to_string());
                }
                self.delist_token(token_id);
                self.change_erc721_token_owner( token_id,  buyer_address.to_string(), self.get_erc721_token_owner( token_id).unwrap().to_string());
                Ok(())
            } else {
                emit_report(format!("Token with id {} is not for sale", token_id)).await;
                Err("Token is not for sale".to_string())
            }
        } else {
            emit_report(format!("Token with id {} not found", token_id)).await;
            Err("Token not found".to_string())
        }
    }
}


async fn handle_erc20_deposit(depositor_address: String, amount_deposited: u128, token_address: String, storage: &mut Storage) {
    if token_address.to_lowercase() == storage.erc20_token.to_lowercase() {
        storage.increase_user_balance(depositor_address, amount_deposited);
        println!("Token deposit processed successfully");
    } else {
        println!("Unsupported token deposited");
        emit_report("Unsupported token deposited".into()).await;
    }
}

async fn handle_erc721_deposit(depositor_address: String, token_id: u128, token_address: String, storage: &mut Storage) {
    if token_address.to_lowercase() == storage.erc721_token.to_lowercase() {
        storage.deposit_erc721_token(depositor_address, token_id);
        println!("Token deposit processed successfully");
    } else {
        println!("Unsupported token deposited");
        emit_report("Unsupported token deposited".into()).await;
    }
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

async fn handle_list_token(caller_address: String, user_input: JsonValue, storage: &mut Storage) {
    let token_id = extract_field(&user_input, "token_id").await.unwrap();
    let price_str = extract_field(&user_input, "price").await.unwrap();
    let token_id: u128 = token_id.parse().unwrap();
    let price: u128 = price_str.parse().unwrap();
    let address_0 = String::from("0x000000");

    let token_owner = storage.get_erc721_token_owner(token_id).unwrap_or(&address_0);
    if token_owner.to_lowercase() != caller_address.to_lowercase() {
        emit_report("Caller is not the owner of token, therefore cannot list".into()).await;
    } else {
        storage.list_token_for_sale( price, token_id);
        println!("Token listed for sale successfully");
    }
}

async fn handle_purchase_token(sender: String, user_input: JsonValue, storage: &mut Storage) {
    let token_id: u128 = extract_field(&user_input, "token_id").await.unwrap().parse().unwrap();
    let token_market_data = storage.get_token_market_data(token_id).unwrap_or(MarketData { erc721_token_price: 0, token_id: token_id, for_sale: false });

    if token_market_data.for_sale != true {
        emit_report("TOKEN NOT LISTED FOR SALE!!".to_string()).await;
    }
    match storage.purchase_erc721_token(&sender, token_id).await {
        Ok(_) => println!("Token purchased successfully"),
        Err(e) => {emit_report("Failed to purchase token".into()).await; println!("Failed to purchase token: {}", e);}
    }
}

async fn handle_withdraw_token(sender: String, user_input: JsonValue, storage: &mut Storage) {
    let token_id: u128 = extract_field(&user_input, "token_id").await.unwrap().parse().unwrap();
    let token_market_data = storage.get_token_market_data(token_id).unwrap_or(MarketData { erc721_token_price: 0, token_id: token_id, for_sale: false });
    let zero_address = String::from("0x0000000000000000000000000000000000000000");

    if token_market_data.for_sale == true {
        emit_report("TOKEN ALREADY LISTED FOR SALE!!".to_string()).await;
    }

    storage.change_erc721_token_owner(token_id, zero_address, sender.clone());

    let args = vec![
        Token::Address(storage.app_address.parse().unwrap()),
        Token::Address(sender.parse().unwrap()),
        Token::Uint(token_id.into()),
    ];
    let function_sig = "transferFrom(address,address,uint256)";
    let voucher = structure_voucher(function_sig, &sender, args, 0);
    emit_voucher(voucher).await;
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
    let zero_address = "0x0000000000000000000000000000000000000000".to_string();
    let app_addr = request["data"]["metadata"]["app_contract"]
    .as_str()
    .ok_or("Missing payload")?;

    if storage.app_address == zero_address {
        storage.app_address = app_addr.to_string();
        println!("APPLICATION ADDRESS SET TO: {}", app_addr)
    }
    let sender = request["data"]["metadata"]["msg_sender"]
        .as_str()
        .ok_or("Missing msg_sender in metadata")?
        .to_string();
    
    match sender.as_str() {
       s if s.to_lowercase() == storage.erc20_portal_address.as_str().to_lowercase() => {
            println!("Deposit detected from portal: {}", sender);
            let (deposited_token, receiver_address, amount) = token_deposit_parse(&_payload)?;
            println!("Deposited token: {}, Receiver: {}, Amount: {}", deposited_token, receiver_address, amount);
            handle_erc20_deposit(receiver_address.to_lowercase(), amount, deposited_token.to_lowercase(), storage).await;
        },
        s if s.to_lowercase() == storage.erc721_portal_address.as_str().to_lowercase() => {
            println!("Deposit detected from portal: {}", sender);
            let (deposited_token, receiver_address, token_id) = token_deposit_parse(&_payload)?;
            println!("Deposited token: {}, Receiver: {}, Token ID: {}", deposited_token, receiver_address, token_id);
            handle_erc721_deposit(receiver_address.to_lowercase(), token_id, deposited_token.to_lowercase(), storage).await;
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
                println!("Decoded payload is not a JSON object");
            }

            if let Some(method_str) = payload_json["method"].as_str() {
                match method_str {
                    "list_token" => { handle_list_token(sender.to_lowercase(), payload_json.clone(), storage).await; },
                    "purchase_token" => {handle_purchase_token(sender.to_lowercase(), payload_json.clone(), storage).await; },
                    "withdraw_token" => { handle_withdraw_token(sender.to_lowercase(), payload_json.clone(), storage).await;},
                    _ => {emit_report("Unknown method in payload".into()).await; println!("Unknown method in payload")},
                }
            } else {
                emit_report("Missing or invalid method field in payload".into()).await;
                println!("Missing or invalid method field in payload");
            }
        }
    }
    Ok("accept")
}

pub async fn handle_inspect(
    _client: &hyper::Client<hyper::client::HttpConnector>,
    _server_addr: &str,
    request: JsonValue,
    storage: &mut Storage,
) -> Result<&'static str, Box<dyn std::error::Error>> {
    println!("Received inspect request data {}", &request);
    let _payload = request["data"]["payload"]
        .as_str()
        .ok_or("Missing payload")?;

    let payload_str = hex_to_string(_payload)?;
    println!("Decoded payload: {}", payload_str);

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

    if let Some(method_str) = payload_json["method"].as_str() {
        match method_str {
            "get_user_erc20_balance" => {  
                let user_address = extract_field(&payload_json, "user_address").await.unwrap().to_lowercase(); 
                let user_balance = storage.get_user_erc20_token_balance(user_address.as_str()).unwrap_or(&0);
                emit_report(format!("User: {}, balance: {}", user_address, user_balance)).await;
            },
            "get_user_erc721_balance" => {
                let alt: Vec<u128> = Vec::new();  
                let user_address = extract_field(&payload_json, "user_address").await.unwrap().to_lowercase(); 
                let user_balance: &Vec<u128> = storage.get_user_erc721_token_balance(user_address.clone()).unwrap_or(&alt);
                if user_address.is_empty() {
                    emit_report(format!("User: {}, balance: None", user_address)).await;
                } else {
                    emit_report(format!("User: {}, balance: {:?}", user_address, user_balance)).await;
                }
            },
            "get_token_owner" => {  
                let alt = String::from("0x000000000000");
                let token_id: u128 = extract_field(&payload_json, "token_id").await.unwrap_or("0".to_string()).parse().unwrap_or(0);
                let token_owner = storage.get_erc721_token_owner(token_id).unwrap_or(&alt);
                emit_report(format!("Token id: {}, owner: {}", token_id, token_owner)).await;
            },
            "get_all_listed_tokens" => {  
                let listed_tokens = storage.get_listed_tokens();
                emit_report(format!("All listed tokens are: {:?}", listed_tokens)).await;
            },
            "get_token_market_data" => {  
                let token_id: u128 = extract_field(&payload_json, "token_id").await.unwrap_or("0".to_string()).parse().unwrap_or(0);
                if let Some(token_data) = storage.get_token_market_data(token_id) {
                    emit_report(format!("Token_id: {}, Market_data: {:?}", token_id, token_data)).await;
                } else {
                    emit_report("Token Market Data not Found".into()).await;
                }
            },
            _ => {emit_report("Unknown method in payload".into()).await; println!("Unknown method in payload")},
        }
    } else {
        emit_report("Missing or invalid method field in payload".into()).await;
        println!("Missing or invalid method field in payload");
    }
    Ok("accept")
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = hyper::Client::new();
    let server_addr = env::var("ROLLUP_HTTP_SERVER_URL")?;

    let erc721_portal_address = String::from("0xc700d52F5290e978e9CAe7D1E092935263b60051");
    let erc20_portal_address = String::from("0xc700D6aDd016eECd59d989C028214Eaa0fCC0051");
    let erc20_token = String::from("0xFBdB734EF6a23aD76863CbA6f10d0C5CBBD8342C");
    let erc721_token = String::from("0xBa46623aD94AB45850c4ecbA9555D26328917c3B");
    let mut storage = Storage::new(erc721_portal_address, erc20_portal_address, erc721_token, erc20_token);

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
                "advance_state" => handle_advance(&client, &server_addr[..], req,  &mut storage).await?,
                "inspect_state" => handle_inspect(&client, &server_addr[..], req,  &mut storage).await?,
                &_ => {
                    eprintln!("Unknown request type");
                    "reject"
                }
            };
        }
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

fn structure_voucher(
    function_signature: &str,
    destination: &str,
    args: Vec<Token>,
    value: u128,
) -> JsonValue {
    let selector = &id(function_signature)[..4];

    let encoded_args = encode(&args);

    let mut payload_bytes = Vec::new();
    payload_bytes.extend_from_slice(selector);
    payload_bytes.extend_from_slice(&encoded_args);

    let payload = format!("0x{}", hex::encode(payload_bytes));

    let response = object! {
        "destination" => format!("{}", destination),
        "payload" => format!("{}", payload),
        "value" => format!("0x{}", hex::encode(value.to_be_bytes())),
    };

    return response;
}

async fn emit_voucher( voucher: JsonValue) -> Option<bool> {
    let server_addr = env::var("ROLLUP_HTTP_SERVER_URL").expect("ROLLUP_HTTP_SERVER_URL not set");
    let client = hyper::Client::new();

    let request = hyper::Request::builder()
    .method(hyper::Method::POST)
    .header(hyper::header::CONTENT_TYPE, "application/json")
    .uri(format!("{}/voucher", server_addr))
    .body(hyper::Body::from(voucher.dump()))
    .ok()?;

    let response = client.request(request).await;

    match response {
        Ok(_) => {
            println!("Voucher generation successful");
            return Some(true);
        }
        Err(e) => {
            println!("Voucher request failed {}", e);
            None
        }
    }
}