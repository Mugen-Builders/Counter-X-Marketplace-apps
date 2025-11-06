import { encodeFunctionData, toHex, zeroHash } from "viem";

const rollup_server = process.env.ROLLUP_HTTP_SERVER_URL;
console.log("HTTP rollup_server url is " + rollup_server);

const asBigInt = (v) => (typeof v === "bigint" ? v : BigInt(v));
const normAddr = (a) => a.toLowerCase();
const ZERO_ADDRESS = "0x0000000000000000000000000000000000000000";
const erc721Abi = [
  {
    name: "transferFrom",
    type: "function",
    stateMutability: "nonpayable",
    inputs: [
      { name: "from", type: "address" },
      { name: "to", type: "address" },
      { name: "tokenId", type: "uint256" },
    ],
    outputs: [],
  },
];

class MarketData {
  constructor(erc721_token_price = 0n, token_id = 0n, for_sale = false) {
    this.erc721_token_price = BigInt(erc721_token_price);
    this.token_id = BigInt(token_id);
    this.for_sale = for_sale;
  }
}

class Storage {
  constructor(erc721_portal_address, erc20_portal_address, erc721_token, erc20_token) {
    this.erc721_portal_address = erc721_portal_address;
    this.erc20_portal_address = erc20_portal_address;
    this.erc721_token = erc721_token;
    this.erc20_token = erc20_token;
    this.application_address = normAddr(ZERO_ADDRESS);

    this.listed_tokens = [];
    this.erc721_token_to_market_data = new Map();
    this.users_erc20_token_balance = new Map();
    this.user_erc721_token_balance = new Map();
    this.erc721_id_to_owner_address = new Map();
  }

  getListedTokens() {
    return this.listed_tokens;
  }

  getAppAddress() {
    return this.application_address;
  }

  setAppAddress(app_addr) {
    this.application_address = normAddr(app_addr);
  }

  getUserERC721TokenBalance(userAddress) {
    console.log("Getting NFT token balance");
    return this.user_erc721_token_balance.get(normAddr(userAddress));
  }


  getERC721TokenOwner(tokenId) {
    return this.erc721_id_to_owner_address.get(asBigInt(tokenId)); 
  }

  getUserERC20TokenBalance(userAddress) {
    console.log(`Getting ERC20 token balance for user: ${userAddress}`);
    return this.users_erc20_token_balance.get(normAddr(userAddress)) || 0n;
  }

  getTokenMarketData(tokenId) {
    return this.erc721_token_to_market_data.get(asBigInt(tokenId)); 
  }

  increaseUserBalance(userAddress, amount) {
    const addr = normAddr(userAddress);
    const current = this.users_erc20_token_balance.get(addr) || 0n;
    this.users_erc20_token_balance.set(addr, current + BigInt(amount));
  }

  async reduceUserBalance(userAddress, amount) {
    const addr = normAddr(userAddress);
    const current = this.users_erc20_token_balance.get(addr);

    if (current === undefined) {
      await emitReport(`User ${addr} record not found`);
      throw new Error("User balance record not found");
    }

    if (current < BigInt(amount)) {
      await emitReport(`User ${addr} has insufficient balance`);
      throw new Error("User has insufficient balance");
    }

    this.users_erc20_token_balance.set(addr, current - BigInt(amount));
  }

  depositERC721Token(userAddress, tokenId) {
    const addr = normAddr(userAddress);
    const tid = asBigInt(tokenId); 
    this.erc721_id_to_owner_address.set(tid, addr);

    let previous_owner = this.getERC721TokenOwner(tid);

    if (normAddr(previous_owner) === normAddr(ZERO_ADDRESS)) {
      this.changeERC721TokenOwner(tid, addr, normAddr(ZERO_ADDRESS));
    } else {
      const tokens = this.user_erc721_token_balance.get(addr) || [];
      if (!tokens.some((t) => t === tid)) tokens.push(tid);
      this.user_erc721_token_balance.set(addr, tokens);
    }
  }

  withdrawERC721Token(token_id, oldOwner) {
    let tid = asBigInt(token_id);
    let old_addr = normAddr(oldOwner);
    
    this.changeERC721TokenOwner(tid, normAddr(ZERO_ADDRESS), old_addr);
  }

  listTokenForSale(price, tokenId) {
    const tid = asBigInt(tokenId); 
    const marketData = new MarketData(price, tid, true);
    this.erc721_token_to_market_data.set(tid, marketData);
    if (!this.listed_tokens.some((id) => id === tid)) this.listed_tokens.push(tid); 
  }

  delistToken(tokenId) {
    const tid = asBigInt(tokenId); 
    const marketData = this.erc721_token_to_market_data.get(tid);
    if (marketData) marketData.for_sale = false;
    this.listed_tokens = this.listed_tokens.filter((id) => id !== tid);
  }

  changeERC721TokenOwner(tokenId, newOwner, oldOwner) {
    const tid = asBigInt(tokenId); 
    const newAddr = normAddr(newOwner);
    const oldAddr = normAddr(oldOwner);

    this.erc721_id_to_owner_address.set(tid, newAddr);

    const newOwnerTokens = this.user_erc721_token_balance.get(newAddr) || [];
    if (!newOwnerTokens.some((id) => id === tid)) newOwnerTokens.push(tid);
    this.user_erc721_token_balance.set(newAddr, newOwnerTokens);

    const oldOwnerTokens = this.user_erc721_token_balance.get(oldAddr) || [];
    this.user_erc721_token_balance.set(oldAddr, oldOwnerTokens.filter((id) => id !== tid));
  }


  async purchaseERC721Token(buyerAddress, erc721TokenAddress, tokenId) {
    const tid = asBigInt(tokenId); 

    const marketData = this.erc721_token_to_market_data.get(tid);
    if (!marketData) {
      await emitReport(`Token ${erc721TokenAddress} with id ${tid} not found`);
      throw new Error("Token not found");
    }
    if (!marketData.for_sale) {
      await emitReport(`Token ${erc721TokenAddress} with id ${tid} is not for sale`);
      throw new Error("Token is not for sale");
    }

    await this.reduceUserBalance(buyerAddress, marketData.erc721_token_price);

    const owner = this.getERC721TokenOwner(tid);
    if (!owner) {
      await emitReport(`Token owner for token ${erc721TokenAddress} with id ${tid} not found`);
      throw new Error("Token owner not found");
    }

    this.increaseUserBalance(owner, marketData.erc721_token_price);
    this.delistToken(tid);
    this.changeERC721TokenOwner(tid, buyerAddress, owner);
  }
}

async function handleERC20Deposit(depositorAddress, amountDeposited, tokenAddress) {
  if (normAddr(tokenAddress) === normAddr(storage.erc20_token)) {
    try {
        storage.increaseUserBalance(depositorAddress, amountDeposited);
        console.log("Token deposit processed successfully");
    } catch (error) {
        console.log("error, handing ERC20 deposit ", error)
       await emitReport(error.toString());
    }
  } else {
    console.log("Unsupported token deposited");
    await emitReport("Unsupported token deposited");
  }
}

async function handleERC721Deposit(depositorAddress, tokenId, tokenAddress) {
  if (normAddr(tokenAddress) === normAddr(storage.erc721_token)) {
    try {
      storage.depositERC721Token(depositorAddress, tokenId);
      console.log("Token deposit processed successfully");
    } catch (error) {
      console.log("error, handing ERC721 deposit ", error)
      await emitReport(error.toString());
    }
  } else {
    console.log("Unsupported token deposited");
    await emitReport("Unsupported token deposited");
  }
}

function tokenDepositParse(payload) {
  const hexstr = payload.startsWith("0x") ? payload.slice(2) : payload;
  const bytes = Buffer.from(hexstr, "hex");

  if (bytes.length < 20 + 20 + 32) {
    throw new Error(`payload too short: ${bytes.length} bytes`);
  }

  const token = bytes.slice(0, 20);
  const receiver = bytes.slice(20, 40);
  const amount_be = bytes.slice(40, 72);

  for (let i = 0; i < 16; i++) {
    if (amount_be[i] !== 0) {
      throw new Error("amount too large for u128");
    }
  }

  const lo = amount_be.slice(16);
  let amount = 0n;
  for (const b of lo) {
    amount = (amount << 8n) + BigInt(b);
  }

  console.log(token.toString("hex"), receiver.toString("hex"), amount_be.toString("hex"))

  return {
    token: "0x" + token.toString("hex"),
    receiver: "0x" + receiver.toString("hex"),
    amount: amount.toString(),
  };
}

async function extractField(json, field) {
  const value = json[field];

  if (typeof value === "string" && value.trim() !== "") {
    return value;
  } else {
    await emitReport(`Missing or invalid ${field} field in payload`);
    throw new Error(`Missing or invalid ${field} field in payload`);
  }
}

// "{"token_id": "1", "price":"100"}"
async function handleListToken(callerAddress, userInput) {
  try {
    const tokenIdStr = await extractField(userInput, "token_id");
    const priceStr   = await extractField(userInput, "price");

    const tokenId = BigInt(tokenIdStr);
    const price   = BigInt(priceStr);

    const tokenOwner = storage.getERC721TokenOwner(tokenId);

    console.log("TOKEN OWNER:", tokenOwner, "TOKEN ID: ", tokenId, "TOKEN PRICE: ", price);

    if (!tokenOwner) {
      console.log("ERROR: owner not found for token", tokenId.toString());
      await emitReport("Owner not found for token");
      return;
    }

    if (normAddr(tokenOwner) !== normAddr(callerAddress)) {
      await emitReport("Caller is not the owner of token, cannot list");
      return;
    }

    storage.listTokenForSale(price, tokenId);
    console.log("Token listed for sale successfully");
    await emitReport(`Listed token ${tokenId.toString()} for ${price.toString()}`);
  } catch (error) {
    console.log("error listing token: ", error);
    await emitReport(error.toString());
  }
}

async function handlePurchaseToken(callerAddress, userInput) {
  try {
    const erc721TokenAddress = normAddr(storage.erc721_token);
    const tokenId = BigInt(await extractField(userInput, "token_id"));

    try {
      await storage.purchaseERC721Token(callerAddress, erc721TokenAddress, tokenId);
      console.log("Token purchased successfully");
      await emitReport(`Purchased token ${tokenId.toString()}`);
    } catch (e) {
      await emitReport(`Failed to purchase token: ${e.message}`);
      console.log(`Failed to purchase token: ${e.message}`);
    }
  } catch (error) {
    console.log("error purchasing token: ", error);
    await emitReport(error.toString());
  }
}

async function handleWithdrawERC721Token(callerAddress, userInput) {
  try {
    const tokenId = BigInt(await extractField(userInput, "token_id"));
    let recorded_owner = storage.getERC721TokenOwner(tokenId);

    if (normAddr(callerAddress) != normAddr(recorded_owner)) {
      console.log("Not Authorized to withdraw token id:", tokenId)
      await emitReport("Not Authorized to withdraw token id:", tokenId)
    } else {
      storage.withdrawERC721Token(tokenId, callerAddress);
      console.log("Token withdrawn successfully");

      let voucher = structureVoucher({
        abi: erc721Abi,
        functionName: "transferFrom",
        args: [storage.application_address, callerAddress, tokenId],
        destination: storage.erc721_token,
      })

      emitVoucher(voucher);

      await emitReport("Purchased token {token_id}");
    }
  } catch (error) {
    console.log("error withdrawing token: ", error);
    await emitReport(error.toString());
  }
}

function hexToString(hex) {
  if (typeof hex !== "string") return "";
  if (hex.startsWith("0x")) hex = hex.slice(2);
  return Buffer.from(hex, "hex").toString("utf8");
}

async function handle_advance(data) {
  console.log("Received advance request data " + JSON.stringify(data));

  const sender = data["metadata"]["msg_sender"];
  app_contract = normAddr(data["metadata"]["app_contract"])

  if (normAddr(storage.application_address) == normAddr(ZERO_ADDRESS)) {
    storage.setAppAddress(app_contract);
    console.log("APPLICATION ADDRESS SET TO:: ", storage.application_address);
  }

  const payload = hexToString(data.payload);

  if (normAddr(sender) == normAddr(storage.erc20_portal_address)) {
    console.log("CALL FROM ERC20 PORTAL")
    let { token, receiver, amount } = tokenDepositParse(data.payload);
    console.log("ARGUMENTS!!!!:", token, receiver, amount);
    await handleERC20Deposit(receiver, amount, token);
  } else if (normAddr(sender) == normAddr(storage.erc721_portal_address)) {
    console.log("received call from ERC721 PORTAL");
    let { token, receiver, amount } = tokenDepositParse(data.payload)
    console.log(token, receiver, amount);
    await handleERC721Deposit(receiver, amount, token);
  } else {
    const payload_obj = JSON.parse(payload);
    let method = payload_obj["method"];
    switch (method) {
      case "list_token": {
        console.log("requested list token");
        await handleListToken(sender, payload_obj)
        break;
      }
      case "purchase_token": {
        console.log("requested purchase token");
        await handlePurchaseToken(sender, payload_obj);
        break;
      }
      case "withdraw_token": {
        console.log("requested withdraw token"); 
        await handleWithdrawERC721Token(sender, payload_obj);
        break;
      }
      default: {console.log("Unwupported method called!!")}
    }

  }

  return "accept";
}

async function handle_inspect(data) {
  console.log("Received inspect request data " + JSON.stringify(data));

  const payload = hexToString(data.payload);
  let payload_obj;

  try {
    payload_obj = JSON.parse(payload);
  } catch (e) {
    await emitReport("Invalid payload JSON");
    return "accept";
  }

  if (!payload_obj) {
    await emitReport("Invalid payload object");
    return "accept";
  }

  switch (payload_obj.method) {
    case "get_user_erc20_balance": {
      const user_address = payload_obj["user_address"]; 
      const bal = storage.getUserERC20TokenBalance(normAddr(user_address));
      await emitReport(`User: ${user_address} Balance: ${bal.toString()}`);
      break;
    }
    case "get_user_erc721_balance": {
      const user_address = payload_obj["user_address"];
      const tokens = storage.getUserERC721TokenBalance(normAddr(user_address)) || [];
      if (tokens.length > 0) { 
        await emitReport(`User: ${user_address} Balance: ${tokens.map(String).join(",")}`);
      } else {
        await emitReport(`User: ${user_address} Balance: None`);
      }
      break;
    }
    case "get_token_owner": {
      const token_id = BigInt(payload_obj["token_id"]);
      const token_owner = storage.getERC721TokenOwner(token_id);
      await emitReport(`Token_id: ${token_id.toString()} owner: ${token_owner ?? "None"}`); 
      break;
    }
    case "get_all_listed_tokens": {
      const listed_tokens = storage.getListedTokens();
      await emitReport(`All listed tokens are: ${listed_tokens.map(String).join(",")}`);
      break;
    }
    case "get_token_market_data": {
      const token_id = BigInt(payload_obj["token_id"]);
      const md = storage.getTokenMarketData(token_id);
      if (md) {
        await emitReport(`Token_id: ${token_id.toString()}, Market_data: ${JSON.stringify(md)}`);
      } else {
        await emitReport("Token market data does not exist!");
      }
      break;
    }
    default: {
      console.log("Unsupported method called!!");
      await emitReport("Unsupported inspect method");
    }
  }
  return "accept";
}

function stringToHex(str) {
  if (typeof str !== "string") {
    throw new Error("stringToHex: input must be a string");
  }
  const utf8 = Buffer.from(str, "utf8");
  return "0x" + utf8.toString("hex");
}

function structureVoucher({ abi, functionName, args, destination, value = 0n }) {
  const payload = encodeFunctionData({
    abi,
    functionName,
    args,
  });

  const valueHex = value === 0n ? zeroHash : toHex(BigInt(value));

  return {
    destination,
    payload,
    value: valueHex,
  }
}

const emitVoucher = async (voucher) => {
  try {
    await fetch(rollup_server + "/voucher", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
      },
      body: JSON.stringify(voucher),
    });
  } catch (error) {
    console.log("error emitting voucher: ", error)
  }
};



const emitReport = async (payload) => {
  let hexPayload = stringToHex(payload);
  try {
    await fetch(rollup_server + "/report", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ payload: hexPayload }),
    });
  } catch (error) {
    console.log("error emitting report: ", error)
  }
};

var handlers = {
  advance_state: handle_advance,
  inspect_state: handle_inspect,
};

let erc721_portal_address = "0xc700d52F5290e978e9CAe7D1E092935263b60051";
let erc20_portal_address = "0xc700D6aDd016eECd59d989C028214Eaa0fCC0051";
let erc20_token = "0xFBdB734EF6a23aD76863CbA6f10d0C5CBBD8342C";
let erc721_token = "0xBa46623aD94AB45850c4ecbA9555D26328917c3B";

var storage = new Storage(erc721_portal_address, erc20_portal_address, erc721_token, erc20_token);

var finish = { status: "accept" };

(async () => {
  while (true) {
    const finish_req = await fetch(rollup_server + "/finish", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ status: "accept" }),
    });

    console.log("Received finish status " + finish_req.status);

    if (finish_req.status == 202) {
      console.log("No pending rollup request, trying again");
    } else {
      const rollup_req = await finish_req.json();
      var handler = handlers[rollup_req["request_type"]];
      finish["status"] = await handler(rollup_req["data"]);
    }
  }
})();
