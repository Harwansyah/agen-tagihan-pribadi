// Agen Tagihan Pribadi — integrasi Terminal 3 (T3N) untuk DoraHacks
// "Terminal 3 Build+Scale Agent Micro Grant".
//
// Alur lengkap mengikuti panduan resmi docs.terminal3.io:
//   1. Autentikasi sebagai tenant (T3N_API_KEY) -> tenantDid
//   2. TenantClient -> organisasi -> agen -> danai agen 5 kredit
//   3. Daftarkan kontrak TEE (agen-tagihan-pribadi.wasm) + buat map privat
//   4. Simpan tagihan, beri agen izin `check` (+ `summary` tetap milik penjual),
//      tanya agen, lihat activity log.
//
// Jalankan dengan flag, contoh:
//   T3N_API_KEY=... npx tsx quickstart.ts --register --store --grant --check --summary
//
// Kunci API TIDAK PERNAH ditulis ke file: baca dari environment saja.
// ORG_DID, AGENT_DID, AGENT_API_KEY, CONTRACT_ID disimpan di .env (git-ignored)
// setelah pertama kali dibuat — jangan buat ulang.
import { readFile, appendFile } from "fs/promises";
import {
  T3nClient,
  TenantClient,
  setEnvironment,
  loadWasmComponent,
  resolveTrustAnchor,
  eth_get_address,
  metamask_sign,
  createEthAuthInput,
  getNodeUrl,
  getContractVersion,
  fanOutGrant,
  invoke,
  toBaseUnits,
  createOrgDataClientFromSession,
  type BoundGrant,
} from "@terminal3/t3n-sdk";

setEnvironment("testnet"); // cluster publik; ganti ke "production" saat go-live

const T3N_API_KEY = process.env.T3N_API_KEY;
if (!T3N_API_KEY) {
  console.error("T3N_API_KEY belum diset. Klaim kunci di https://www.terminal3.io/claim-page");
  console.error("lalu jalankan: T3N_API_KEY=<kunci> npx tsx quickstart.ts");
  process.exit(1);
}

const wasmComponent = await loadWasmComponent(); // semua kripto jalan di komponen ini
const address = eth_get_address(T3N_API_KEY);

const t3n = new T3nClient({
  trustAnchor: await resolveTrustAnchor("testnet"),
  wasmComponent,
  handlers: {
    EthSign: metamask_sign(address, undefined, T3N_API_KEY),
  },
});

await t3n.handshake();
const did = await t3n.authenticate(createEthAuthInput(address));
const tenantDid = did.value; // did:t3n:... — jangan pernah hardcode atau derive sendiri
console.log("Connected as:", tenantDid);

const tenant = new TenantClient({
  t3n,
  baseUrl: getNodeUrl(),
  tenantDid,
});
await tenant.tenant.me();
console.log("TenantClient ready.");

// ---------------------------------------------------------------- organisasi
async function recordEnv(key: string, value: string) {
  await appendFile(".env", `${key}=${value}\n`);
}

let orgDid = process.env.ORG_DID;
if (!orgDid) {
  orgDid = (await t3n.createOrganisation("Agen Tagihan Pribadi")).value;
  console.log(`Created organisation ${orgDid}`);
  await recordEnv("ORG_DID", orgDid);
}

// ---------------------------------------------------------------- agen
let agentDid = process.env.AGENT_DID;
let agentApiKey = process.env.AGENT_API_KEY;
if (!agentDid) {
  const agent = await t3n.createAgent(orgDid, "Agen Tagihan");
  agentDid = agent.agentDid.value;
  agentApiKey = agent.apiKey; // shown once — save it now, it cannot be recovered
  console.log(`Created agent ${agentDid}`);
  console.log("Agent apiKey saved to .env (shown once, never printed)");
  await recordEnv("AGENT_DID", agentDid);
  await recordEnv("AGENT_API_KEY", agentApiKey);
}

if (process.argv.includes("--fund-agent")) {
  await t3n.fundAgent(agentDid, toBaseUnits(5)); // 5 kredit dari saldo sendiri
  console.log(`Funded ${agentDid} with 5 credits`);
}

if (process.argv.includes("--agents")) {
  const orgData = createOrgDataClientFromSession(t3n, getNodeUrl());
  const { agents } = await orgData.listAgents({ orgDid });
  console.log("Agents:", agents.map((a) => `${a.name} (${a.did})`));
}

console.log(`Balance: ${(await t3n.getBalance()).available} base units`);

// ---------------------------------------------------------------- kontrak
const WASM_PATH = "../contract/target/wasm32-wasip2/release/agen_tagihan_pribadi.wasm";
const CONTRACT_TAIL = "tagihan-vault";
const CONTRACT_VERSION = "0.1.1";
const MAP_TAIL = "tagihan";

const tenantId = tenantDid.slice("did:t3n:".length);
const contractName = `z:${tenantId}:${CONTRACT_TAIL}`;
let contractVersion = CONTRACT_VERSION;
try {
  contractVersion = await getContractVersion(getNodeUrl(), contractName);
} catch {
  // not registered yet — the --register step below registers it
}

if (process.argv.includes("--register")) {
  let contractId: number | undefined;
  try {
    const result = await tenant.contracts.register({
      tail: CONTRACT_TAIL,
      version: CONTRACT_VERSION,
      wasm: await readFile(WASM_PATH),
    });
    contractId = result.contract_id; // numerik — simpan: CONTRACT_ID=<id>
    console.log(`registered ${contractName} as contract id ${contractId} — save it: CONTRACT_ID=${contractId}`);
    await recordEnv("CONTRACT_ID", String(contractId));
    contractVersion = CONTRACT_VERSION; // invoke steps below must use the just-registered version
  } catch (err) {
    // Aman diulang: versi ini sudah terdaftar, tidak ada yang perlu dilakukan.
    if (!/not higher than current version/i.test(String((err as Error).message))) throw err;
    console.log(`${contractName} ${CONTRACT_VERSION} is already registered. To register a new build, raise CONTRACT_VERSION.`);
  }

  if (contractId !== undefined) {
    // Map privat, hanya boleh dibaca/ditulis oleh kontrak ini.
    const acl = { writers: { only: [contractId] }, readers: { only: [contractId] } };
    try {
      await tenant.maps.create({ tail: MAP_TAIL, visibility: "private", ...acl });
      console.log(`created map z:${tenantId}:${MAP_TAIL} for contract id ${contractId}`);
    } catch (err) {
      if (!/already.?exists/i.test(String((err as Error).message))) throw err;
      await tenant.maps.update(MAP_TAIL, acl);
      console.log(`map z:${tenantId}:${MAP_TAIL} already existed — now granted to contract id ${contractId}`);
    }
  }
}

// ---------------------------------------------------------------- simpan (sebagai penjual)
if (process.argv.includes("--store")) {
  const storeIdx = process.argv.indexOf("--store");
  const storeArg = process.argv[storeIdx + 1];
  const storeFile = storeArg && !storeArg.startsWith("--") ? storeArg : "../contract/examples/tagihan.json";
  const tagihan = JSON.parse(await readFile(storeFile, "utf8"));
  const stored = await t3n.executeAndDecode({
    contract_id: contractName,
    contract_version: contractVersion,
    function_name: "store",
    input: tagihan,
  });
  console.log("store:", stored); // { stored: true, id: "INV-2026-0001" }
}

// ---------------------------------------------------------------- beri izin ke agen
if (process.argv.includes("--grant")) {
  await t3n.updateMemberDelegation(
    fanOutGrant<BoundGrant>(
      {
        grantee: agentDid, // agen dari Create Organisation
        contract_id: contractName, // z:<tid>:tagihan-vault
        scopes: [], // vault hanya baca map-nya sendiri, tanpa profile paths
        allowed_hosts: [], // vault tidak memanggil ke luar
      },
      ["check"], // satu fungsi saja; store, summary, dan forget tetap tertutup
    ),
  );
  console.log(`granted ${agentDid} → ${contractName}:check`);
}

// ---------------------------------------------------------------- tanya agen
if (process.argv.includes("--check")) {
  const result = await invoke({
    baseUrl: getNodeUrl(),
    apiKey: agentApiKey ?? process.env.AGENT_API_KEY!, // kunci agen sendiri — jangan pernah T3N_API_KEY
    request: {
      contract_id: contractName,
      contract_version: contractVersion,
      function_name: "check",
      pii_did: tenantDid, // pelanggan yang diwakili panggilan ini — kamu, di sini
      input: {
        rules: {
          any_overdue: true,
          total_outstanding_at_least: 300000, // Rp 300.000
          unpaid_count_at_least: 2,
          customer_has_unpaid: "Warung Bu Siti",
        },
      },
    },
  });
  console.log("check:", JSON.stringify(result));
}

// ---------------------------------------------------------------- ringkasan (penjual saja)
if (process.argv.includes("--summary")) {
  const result = await t3n.executeAndDecode({
    contract_id: contractName,
    contract_version: contractVersion,
    function_name: "summary",
    input: {},
  });
  console.log("summary:", JSON.stringify(result));
}

// ---------------------------------------------------------------- activity log
if (process.argv.includes("--log")) {
  try {
    const page = await t3n.getActivityLog({ limit: 20, custom: { vault_op: "check" } });
    for (const e of page.entries) {
      console.log(e.caller_type, e.actor, "for", e.on_behalf_of, e.function, e.outcome, e.custom);
    }
  } catch (err) {
    // Documented platform limit: a caller in more than one organisation is
    // refused — no single scope to read. The log is diagnostic only; the
    // store/grant/check/summary steps above already proved the flow.
    console.log(`activity log unavailable: ${String((err as Error).message ?? err)}`);
  }
}
