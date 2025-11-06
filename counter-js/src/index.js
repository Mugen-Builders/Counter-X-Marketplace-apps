const rollup_server = process.env.ROLLUP_HTTP_SERVER_URL;
console.log("HTTP rollup_server url is " + rollup_server);

class Counter {
  constructor() {
    this.count = 0;
  }

  increment() {
    this.count += 1;
    return this.count;
  }

  decrement() {
    this.count -= 1;
    return this.count;
  }

  get() {
    return this.count;
  }
}

var counter = new Counter();

function _hex_to_str(hex) {
  var str = "";
  for (var i = 0; i < hex.length; i += 2) {
    var charCode = parseInt(hex.substr(i, 2), 16);
    if (charCode) {
      str += String.fromCharCode(charCode);
    }
  }
  return str;
} 
async function handle_advance(data) {
  console.log("Received advance request data " + JSON.stringify(data));
  var _payload = data["payload"] || "";
  var payload_str = _hex_to_str(_payload);

  if (payload_str === "increment") {
    var new_val = counter.increment();
    console.log(`Counter increment requested, new count value: ${new_val}`);
  } else if (payload_str === "decrement") {
    var new_val = counter.decrement();
    console.log(`Counter decrement requested, new count value: ${new_val}`);
  } else {
    console.log(`Unknown payload command: ${payload_str}`);
  } 

  console.log(`Advance state logic executed: ${payload_str}`);

  return "accept";
}

async function handle_inspect(data) {
  console.log("Received inspect request data " + JSON.stringify(data));
  var _payload = data["payload"] || "";
  var payload_str = _hex_to_str(_payload);

  if (payload_str.includes("get_count")) {
    console.log(`Current counter value: ${counter.get()}`);
  } else {
    console.log(`Unknown payload command: ${payload_str}`);
  }

  console.log(`Inspect state logic executed: ${payload_str}`);
  return "accept";
}

var handlers = {
  advance_state: handle_advance,
  inspect_state: handle_inspect,
};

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
