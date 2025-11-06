from os import environ
import logging
import requests
import binascii
import json
from eth_utils import function_signature_to_4byte_selector
from eth_abi import encode

logging.basicConfig(level="INFO")
logger = logging.getLogger(__name__)

rollup_server = environ["ROLLUP_HTTP_SERVER_URL"]
logger.info(f"HTTP rollup_server url is {rollup_server}")


def norm_addr(addr: str) -> str:
    return addr.lower()

def as_int(v) -> int:
    return v if isinstance(v, int) else int(v)

def string_to_hex(s: str) -> str:
    return "0x" + binascii.hexlify(s.encode("utf-8")).decode()

def hex_to_string(hexstr: str) -> str:
    if not isinstance(hexstr, str):
        return ""
    if hexstr.startswith("0x"):
        hexstr = hexstr[2:]
    if hexstr == "":
        return ""
    try:
        return binascii.unhexlify(hexstr).decode("utf-8")
    except UnicodeDecodeError:
        return "0x" + hexstr

def token_deposit_parse(payload_hex: str):
    hexstr = payload_hex[2:] if payload_hex.startswith("0x") else payload_hex
    b = binascii.unhexlify(hexstr)

    if len(b) < 20 + 20 + 32:
        raise ValueError(f"payload too short: {len(b)} bytes")

    token = b[0:20]
    receiver = b[20:40]
    amount_be = b[40:72]

    val = int.from_bytes(amount_be, byteorder="big", signed=False)

    token_hex = "0x" + token.hex()
    receiver_hex = "0x" + receiver.hex()
    return {
        "token": token_hex,
        "receiver": receiver_hex,
        "amount": str(val), 
    }

def extract_field(obj: dict, field: str) -> str:
    v = obj.get(field, None)
    if isinstance(v, str) and v.strip() != "":
        return v
    raise ValueError(f"Missing or invalid {field} field in payload")


def emitReport(payload: str):
    hex_payload = string_to_hex(payload)
    try:
        response = requests.post(
            f"{rollup_server}/report",
            json={"payload": hex_payload},
            headers={"Content-Type": "application/json"},
            timeout=5,
        )
        logger.info(f"emit_report → status {response.status_code}")
    except requests.RequestException as error:
        logger.error("Error emitting report: %s", error)

def structure_voucher(function_signature, destination, types, values, value=0) -> dict:
    selector = function_signature_to_4byte_selector(function_signature)
    encoded_args = encode(types, values)
    payload = "0x" + (selector + encoded_args).hex()

    return {
        "destination": destination,
        "payload": payload,
        "value": hex(value)
    }

def emitVoucher(voucher: dict):
    try:
        response = requests.post(
            f"{rollup_server}/voucher",
            json= voucher,
            headers={"Content-Type": "application/json"},
            timeout=5,
        )
        logger.info(f"emit_voucher → status {response.status_code}")
    except requests.RequestException as error:
        logger.error("Error emitting voucher: %s", error)

class MarketData:
    def __init__(self, erc721_token_price: int, token_id: int, for_sale: bool):
        self.erc721_token_price = as_int(erc721_token_price)
        self.token_id = as_int(token_id)
        self.for_sale = bool(for_sale)

    def __repr__(self):
        return f"MarketData(price={self.erc721_token_price}, token_id={self.token_id}, for_sale={self.for_sale})"


class Storage:
    def __init__(self, erc721_portal_address: str, erc20_portal_address: str,
                 erc721_token: str, erc20_token: str):
        self.erc721_portal_address = norm_addr(erc721_portal_address)
        self.erc20_portal_address = norm_addr(erc20_portal_address)
        self.erc721_token = norm_addr(erc721_token)
        self.erc20_token = norm_addr(erc20_token)
        self.application_address = norm_addr("0x" + "0" * 40)

        self.listed_tokens: list[int] = []
        self.erc721_token_to_market_data: dict[int, MarketData] = {}
        self.users_erc20_token_balance: dict[str, int] = {}
        self.user_erc721_token_balance: dict[str, list[int]] = {}
        self.erc721_id_to_owner_address: dict[int, str] = {}

    def getListedTokens(self):
        return self.listed_tokens

    def getAppAddress(self):
        return self.application_address
    
    def setAppAddress(self, app_addr):
        self.application_address = norm_addr(app_addr)
    def getUserERC721TokenBalance(self, userAddress: str):
        logger.info("Getting NFT token balance")
        return self.user_erc721_token_balance.get(norm_addr(userAddress), [])

    def getERC721TokenOwner(self, tokenId: int):
        logger.info("Getting NFT token owner")
        return self.erc721_id_to_owner_address.get(as_int(tokenId))

    def getUserERC20TokenBalance(self, userAddress: str) -> int:
        addr = norm_addr(userAddress)
        logger.info(f"Getting ERC20 token balance for user: {addr}")
        return self.users_erc20_token_balance.get(addr, 0)

    def getTokenMarketData(self, tokenId: int):
        return self.erc721_token_to_market_data.get(as_int(tokenId))

    def increaseUserBalance(self, userAddress: str, amount):
        addr = norm_addr(userAddress)
        amt = as_int(amount)
        current = self.users_erc20_token_balance.get(addr, 0)
        self.users_erc20_token_balance[addr] = current + amt
        logger.info("User balance increased")

    def reduceUserBalance(self, userAddress: str, amount):
        addr = norm_addr(userAddress)
        amt = as_int(amount)
        current = self.users_erc20_token_balance.get(addr, None)

        if current is None:
            emitReport(f"User {addr} record not found")
            raise ValueError("User balance record not found")

        if current < amt:
            emitReport(f"User {addr} has insufficient balance")
            raise ValueError("User has insufficient balance")

        self.users_erc20_token_balance[addr] = current - amt

    def depositERC721Token(self, userAddress: str, tokenId):
        addr = norm_addr(userAddress)
        tid = as_int(tokenId)
        zero_addr = "0x" + "0" * 40;

        previous_owner: str = self.getERC721TokenOwner(tid);
        
        if norm_addr(previous_owner) == norm_addr(zero_addr):
            self.changeERC721TokenOwner(tid, addr, zero_addr);
        else:        
            self.erc721_id_to_owner_address[tid] = addr
            tokens = self.user_erc721_token_balance.get(addr, [])
            if tid not in tokens:
                tokens.append(tid)
            self.user_erc721_token_balance[addr] = tokens

    def listTokenForSale(self, price, tokenId):
        tid = as_int(tokenId)
        price_ = as_int(price)
        market_data = MarketData(price_, tid, True)
        self.erc721_token_to_market_data[tid] = market_data
        if tid not in self.listed_tokens:
            self.listed_tokens.append(tid)

    def delistToken(self, tokenId):
        tid = as_int(tokenId)
        market_data = self.erc721_token_to_market_data.get(tid)
        if market_data:
            market_data.for_sale = False  
        self.listed_tokens = [i for i in self.listed_tokens if i != tid]

    def changeERC721TokenOwner(self, tokenId, newOwner: str, oldOwner: str):
        tid = as_int(tokenId)
        new_addr = norm_addr(newOwner)
        old_addr = norm_addr(oldOwner)

        self.erc721_id_to_owner_address[tid] = new_addr

        new_tokens = self.user_erc721_token_balance.get(new_addr, [])
        if tid not in new_tokens:
            new_tokens.append(tid)
        self.user_erc721_token_balance[new_addr] = new_tokens

        old_tokens = self.user_erc721_token_balance.get(old_addr, [])
        self.user_erc721_token_balance[old_addr] = [i for i in old_tokens if i != tid]

    def withdrawErc721Token(self, tokenId, oldOwner):
        tid = as_int(tokenId)
        old_addr = norm_addr(oldOwner)
        zero_addr = "0x" + "0" * 40;
        self.changeERC721TokenOwner(tid, zero_addr, old_addr);

    def purchaseERC721Token(self, buyerAddress: str, erc721TokenAddress: str, tokenId):
        tid = as_int(tokenId)
        market_data = self.erc721_token_to_market_data.get(tid)

        if not market_data:
            emitReport(f"Token {erc721TokenAddress} with id {tid} not found")
            raise ValueError("Token not found")

        if not market_data.for_sale:
            emitReport(f"Token {erc721TokenAddress} with id {tid} is not for sale")
            raise ValueError("Token is not for sale")

        self.reduceUserBalance(buyerAddress, market_data.erc721_token_price)

        owner = self.getERC721TokenOwner(tid)
        if not owner:
            emitReport(f"Token owner for token {erc721TokenAddress} with id {tid} not found")
            raise ValueError("Token owner not found")

        self.increaseUserBalance(owner, market_data.erc721_token_price)
        self.delistToken(tid)
        self.changeERC721TokenOwner(tid, buyerAddress, owner)


erc_721_portal_address = "0xc700d52F5290e978e9CAe7D1E092935263b60051"
erc20_portal_address   = "0xc700D6aDd016eECd59d989C028214Eaa0fCC0051"
erc20_token            = "0xFBdB734EF6a23aD76863CbA6f10d0C5CBBD8342C"
erc721_token           = "0xBa46623aD94AB45850c4ecbA9555D26328917c3B"

storage = Storage(erc_721_portal_address, erc20_portal_address, erc721_token, erc20_token)


def handle_erc20_deposit(depositor_address: str, amount_deposited, token_address: str):
    if norm_addr(token_address) == storage.erc20_token:
        try:
            storage.increaseUserBalance(depositor_address, as_int(amount_deposited))
            logger.info("ERC20 deposit processed successfully")
        except Exception as e:
            logger.error("Error handling ERC20 deposit: %s", e)
            emitReport(str(e))
    else:
        logger.info("Unsupported token deposited (ERC20)")
        emitReport("Unsupported token deposited")


def handle_erc721_deposit(depositor_address: str, token_id, token_address: str):
    if norm_addr(token_address) == storage.erc721_token:
        try:
            storage.depositERC721Token(depositor_address, as_int(token_id))
            logger.info("ERC721 deposit processed successfully")
        except Exception as e:
            logger.error("Error handling ERC721 deposit: %s", e)
            emitReport(str(e))
    else:
        logger.info("Unsupported token deposited (ERC721)")
        emitReport("Unsupported token deposited")


def handle_list_token(caller_address: str, payload_obj: dict):
    try:
        token_id_str = extract_field(payload_obj, "token_id")
        price_str    = extract_field(payload_obj, "price")
        token_id = as_int(token_id_str)
        price   = as_int(price_str)

        owner = storage.getERC721TokenOwner(token_id)
        if not owner:
            logger.error("Owner not found for token %s", token_id)
            emitReport("Owner not found for token")
            return

        if norm_addr(owner) != norm_addr(caller_address):
            emitReport("Caller is not the owner of token, cannot list")
            return

        storage.listTokenForSale(price, token_id)
        logger.info("Token listed for sale successfully")
        emitReport(f"Listed token {token_id} for {price}")
    except Exception as e:
        logger.error("Error listing token: %s", e)
        emitReport(str(e))


def handle_purchase_token(caller_address: str, payload_obj: dict):
    try:
        token_id_str = extract_field(payload_obj, "token_id")
        token_id = as_int(token_id_str)
        erc721_addr = storage.erc721_token
        try:
            storage.purchaseERC721Token(caller_address, erc721_addr, token_id)
            logger.info("Token purchased successfully")
            emitReport(f"Purchased token {token_id}")
        except Exception as e:
            emitReport(f"Failed to purchase token: {e}")
            logger.error("Failed to purchase token: %s", e)
    except Exception as e:
        logger.error("Error purchasing token: %s", e)
        emitReport(str(e))

def handle_withdraw_erc721_token(caller_address: str, payload_obj: dict):
    try:
        token_id_str = extract_field(payload_obj, "token_id")
        token_id = as_int(token_id_str)
        recorded_owner = storage.getERC721TokenOwner(token_id);
        
        if norm_addr(recorded_owner) != norm_addr(caller_address):
            print("Not Authorized to withdraw token id: %i", token_id);
            emitReport("Not Authorized to withdraw token id: %i", token_id);
            return
        else:
            try:
                storage.withdrawErc721Token(token_id, caller_address)
                logger.info("Token withdrawal recorded successfully");
                voucher = structure_voucher(
                    "transferFrom(address,address,uint256)",
                    storage.erc721_token,
                    ["address", "address", "uint256"],
                    [ storage.application_address, norm_addr(caller_address), token_id],
                )
                emitVoucher(voucher);
            except Exception as e:
                emitReport(f"Failed to purchase token: {e}")
                logger.error("Failed to purchase token: %s", e)
    except Exception as e:
        logger.error("Error processing withdrawal: %s", e)
        emitReport(str(e))
        

def handle_advance(data):
    logger.info(f"Received advance request data {data}")

    sender = norm_addr(data["metadata"]["msg_sender"])
    app_contract = norm_addr(data["metadata"]["app_contract"])
    zero_addr = norm_addr("0x" + "0" * 40)
    
    if norm_addr(storage.application_address) == zero_addr:
        storage.setAppAddress(app_contract);
    
    payload_hex = data.get("payload", "")
    payload_str = hex_to_string(payload_hex)

    if sender == storage.erc20_portal_address:
        logger.info("Call from ERC20 portal")
        parsed = token_deposit_parse(payload_hex)
        token, receiver, amount = parsed["token"], parsed["receiver"], parsed["amount"]
        handle_erc20_deposit(receiver, int(amount), token)

    elif sender == storage.erc721_portal_address:
        logger.info("Call from ERC721 portal")
        parsed = token_deposit_parse(payload_hex)
        token, receiver, amount = parsed["token"], parsed["receiver"], parsed["amount"]
        handle_erc721_deposit(receiver, int(amount), token)

    else:
        try:
            payload_obj = json.loads(payload_str)
        except Exception:
            emitReport("Invalid payload JSON")
            return "accept"

        method = payload_obj.get("method", "")
        if method == "list_token":
            logger.info("requested list token")
            handle_list_token(sender, payload_obj)
        elif method == "purchase_token":
            logger.info("requested purchase token")
            handle_purchase_token(sender, payload_obj)
        elif method == "withdraw_token":
            logger.info("requested withdraw token (not implemented)")
            handle_withdraw_erc721_token(sender, payload_obj)
        else:
            logger.info("Unsupported method called")
            emitReport("Unsupported method")
    return "accept"


def handle_inspect(data: dict):
    logger.info(f"Received inspect request data {data}")

    payload_str = hex_to_string(data.get("payload", "0x"))
    try:
        payload_obj = json.loads(payload_str)
    except Exception:
        emitReport("Invalid payload string")
        return "accept"

    method = payload_obj.get("method", "")
    if method == "get_user_erc20_balance":
        user_address = norm_addr(payload_obj.get("user_address", ""))
        bal = storage.getUserERC20TokenBalance(user_address)
        emitReport(f"User: {user_address} Balance: {bal}")
    elif method == "get_user_erc721_balance":
        user_address = norm_addr(payload_obj.get("user_address", ""))
        tokens = storage.getUserERC721TokenBalance(user_address) or []
        if len(tokens) > 0:
            emitReport(f"User: {user_address} Balance: {','.join(map(str, tokens))}")
        else:
            emitReport(f"User: {user_address} Balance: None")
    elif method == "get_token_owner":
        token_id = as_int(payload_obj.get("token_id", 0))
        owner = storage.getERC721TokenOwner(token_id)
        emitReport(f"Token_id: {token_id} owner: {owner if owner else 'None'}")
    elif method == "get_all_listed_tokens":
        listed = storage.getListedTokens()
        emitReport("All listed tokens are: " + ",".join(map(str, listed)))
    elif method == "get_token_market_data":
        token_id = as_int(payload_obj.get("token_id", 0))
        md = storage.getTokenMarketData(token_id)
        if md:
            emitReport(f"Token_id: {token_id}, Market_data: {md}")
        else:
            emitReport("Token market data does not exist!")
    else:
        logger.info("Unsupported inspect method")
        emitReport("Unsupported inspect method")

    return "accept"


handlers = {
    "advance_state": handle_advance,
    "inspect_state": handle_inspect,
}

finish = {"status": "accept"}

while True:
    logger.info("Sending finish")
    response = requests.post(rollup_server + "/finish", json=finish)
    logger.info(f"Received finish status {response.status_code}")
    if response.status_code == 202:
        logger.info("No pending rollup request, trying again")
    else:
        rollup_request = response.json()
        data = rollup_request["data"]
        handler = handlers[rollup_request["request_type"]]
        finish["status"] = handler(rollup_request["data"])

