// Agen Tagihan Pribadi — server demo (Node bawaan, tanpa framework).
//
// Dua mode:
//   LIVE — T3N_API_KEY diset: semua panggilan masuk ke kontrak TEE di T3N
//          (testnet). Tagihan tidak pernah bisa dibaca kembali — bahkan server
//          ini pun tidak menyimpannya; daftar di bawah hanya menampilkan apa
//          yang kamu simpan di sesi ini.
//   DEMO — tanpa kunci: data disimpan di memori, dengan logika aturan yang
//          sama, supaya UI bisa dicoba. Banner di atas menjelaskan modenya.
//
//   LIVE:  T3N_API_KEY=... ORG_DID=... AGENT_DID=... AGENT_API_KEY=... npx tsx server.ts
//   DEMO:  npx tsx server.ts
//   Buka:  http://localhost:8080
import { createServer, type IncomingMessage, type ServerResponse } from "http";
import { readFile } from "fs/promises";
import { fileURLToPath } from "url";
import { dirname, join } from "path";

const __dirname = dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.PORT ?? 8080);

const LIVE = Boolean(process.env.T3N_API_KEY);
const CONTRACT_VERSION = "0.1.0";
const CONTRACT_TAIL = "tagihan-vault";

// ------------------------------------------------------------------ live T3N
// Diimpor dinamis supaya mode demo tetap jalan tanpa kunci.
let live: {
  tenantDid: string;
  contractName: string;
  execute: (fn: string, input: unknown) => Promise<unknown>;
  agentCheck: (rules: Record<string, unknown>) => Promise<unknown>;
} | null = null;

async function initLive() {
  if (!LIVE) return;
  const sdk = await import("@terminal3/t3n-sdk");
  const {
    T3nClient,
    setEnvironment,
    loadWasmComponent,
    resolveTrustAnchor,
    eth_get_address,
    metamask_sign,
    createEthAuthInput,
    getNodeUrl,
    getContractVersion,
    invoke,
  } = sdk as typeof import("@terminal3/t3n-sdk");
  setEnvironment("testnet");
  const key = process.env.T3N_API_KEY!;
  const wasmComponent = await loadWasmComponent();
  const address = eth_get_address(key);
  const t3n = new T3nClient({
    trustAnchor: await resolveTrustAnchor("testnet"),
    wasmComponent,
    handlers: { EthSign: metamask_sign(address, undefined, key) },
  });
  await t3n.handshake();
  const did = await t3n.authenticate(createEthAuthInput(address));
  const tenantDid = did.value;
  const tenantId = tenantDid.slice("did:t3n:".length);
  const contractName = `z:${tenantId}:${CONTRACT_TAIL}`;
  const version = await getContractVersion(getNodeUrl(), contractName);
  live = {
    tenantDid,
    contractName,
    execute: async (fn, input) =>
      t3n.executeAndDecode({
        contract_id: contractName,
        contract_version: version,
        function_name: fn,
        input: input as Record<string, unknown>,
      }),
    agentCheck: async (rules) =>
      invoke({
        baseUrl: getNodeUrl(),
        apiKey: process.env.AGENT_API_KEY!,
        request: {
          contract_id: contractName,
          contract_version: version,
          function_name: "check",
          pii_did: tenantDid,
          input: { rules },
        },
      }),
  };
  console.log("LIVE: connected as", tenantDid, "contract", contractName);
}

// ------------------------------------------------------------------ demo lokal
type Tagihan = {
  id: string;
  pelanggan: string;
  jumlah_rupiah: number;
  jatuh_tempo: string;
  status: "belum_lunas" | "lunas";
  catatan: string;
  dibuat_pada: string;
};
const demoStore: Tagihan[] = [];

function daysOf(date: string): number {
  const [y, m, d] = date.split("-").map(Number);
  return Math.floor(Date.UTC(y, m - 1, d) / 86_400_000);
}
function demoSummary() {
  const today = Math.floor(Date.now() / 86_400_000);
  const unpaid = demoStore.filter((t) => t.status === "belum_lunas");
  return {
    jumlah_tagihan: demoStore.length,
    jumlah_belum_lunas: unpaid.length,
    jumlah_lunas: demoStore.length - unpaid.length,
    total_belum_lunas_rupiah: unpaid.reduce((a, t) => a + t.jumlah_rupiah, 0),
    total_lunas_rupiah: demoStore
      .filter((t) => t.status === "lunas")
      .reduce((a, t) => a + t.jumlah_rupiah, 0),
    jumlah_jatuh_tempo: unpaid.filter((t) => daysOf(t.jatuh_tempo) < today).length,
  };
}
function demoCheck(rules: Record<string, unknown>) {
  const today = Math.floor(Date.now() / 86_400_000);
  const unpaid = demoStore.filter((t) => t.status === "belum_lunas");
  const answers: Record<string, boolean> = {};
  if ("any_overdue" in rules)
    answers.any_overdue = unpaid.some((t) => daysOf(t.jatuh_tempo) < today);
  if (typeof rules.total_outstanding_at_least === "number")
    answers.total_outstanding_at_least =
      unpaid.reduce((a, t) => a + t.jumlah_rupiah, 0) >= rules.total_outstanding_at_least;
  if (typeof rules.unpaid_count_at_least === "number")
    answers.unpaid_count_at_least = unpaid.length >= rules.unpaid_count_at_least;
  if (typeof rules.customer_has_unpaid === "string")
    answers.customer_has_unpaid = unpaid.some((t) => t.pelanggan === rules.customer_has_unpaid);
  return { answers };
}

// ------------------------------------------------------------------ HTTP
function send(res: ServerResponse, code: number, obj: unknown) {
  res.writeHead(code, { "content-type": "application/json; charset=utf-8" });
  res.end(JSON.stringify(obj));
}
async function body(req: IncomingMessage): Promise<unknown> {
  const chunks: Buffer[] = [];
  for await (const c of req) chunks.push(c as Buffer);
  return chunks.length ? JSON.parse(Buffer.concat(chunks).toString("utf8")) : {};
}

const server = createServer(async (req, res) => {
  const url = new URL(req.url ?? "/", "http://localhost");
  try {
    if (req.method === "GET" && url.pathname === "/") {
      const html = await readFile(join(__dirname, "public", "index.html"), "utf8");
      res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
      res.end(html);
      return;
    }
    if (req.method === "GET" && url.pathname === "/api/status") {
      send(res, 200, {
        mode: LIVE ? "live" : "demo",
        connected: Boolean(live),
        tenantDid: live?.tenantDid ?? null,
        contract: live?.contractName ?? null,
        message: LIVE
          ? "Terhubung ke T3N testnet. Tagihan tersimpan di brankas TEE — tidak bisa dibaca kembali."
          : "Mode demo: kunci API belum dipasang. Data hanya di memori server ini, bukan di T3N.",
      });
      return;
    }
    if (req.method === "GET" && url.pathname === "/api/ringkasan") {
      if (live) send(res, 200, await live.execute("summary", {}));
      else send(res, 200, { summary: demoSummary() });
      return;
    }
    if (req.method === "GET" && url.pathname === "/api/tagihan") {
      // Di mode live, brankas TIDAK PERNAH mengembalikan tagihan per item —
      // daftar ini hanya apa yang disimpan di sesi browser ini (localStorage
      // di frontend). Endpoint ini mengembalikan daftar sesi dari demo store.
      send(res, 200, { tagihan: demoStore });
      return;
    }
    if (req.method === "POST" && url.pathname === "/api/tagihan") {
      const t = (await body(req)) as Tagihan;
      if (!t.id || !t.pelanggan || !t.jumlah_rupiah || !t.jatuh_tempo || !t.dibuat_pada) {
        send(res, 400, { error: "id, pelanggan, jumlah_rupiah, jatuh_tempo, dibuat_pada wajib diisi" });
        return;
      }
      if (live) {
        const out = (await live.execute("store", t)) as Record<string, unknown>;
        send(res, 200, out);
      } else {
        if (demoStore.some((x) => x.id === t.id)) {
          send(res, 409, { error: "duplicate id" });
          return;
        }
        demoStore.push(t);
        send(res, 200, { stored: true, id: t.id });
      }
      return;
    }
    if (req.method === "POST" && url.pathname === "/api/tanya") {
      const { rules } = (await body(req)) as { rules: Record<string, unknown> };
      if (live) send(res, 200, await live.agentCheck(rules));
      else send(res, 200, demoCheck(rules));
      return;
    }
    if (req.method === "DELETE" && url.pathname.startsWith("/api/tagihan/")) {
      const id = decodeURIComponent(url.pathname.slice("/api/tagihan/".length));
      if (live) {
        const out = (await live.execute("forget", { id })) as Record<string, unknown>;
        send(res, 200, out);
      } else {
        const i = demoStore.findIndex((x) => x.id === id);
        if (i < 0) send(res, 200, { deleted: false });
        else {
          demoStore.splice(i, 1);
          send(res, 200, { deleted: true });
        }
      }
      return;
    }
    send(res, 404, { error: "not found" });
  } catch (err) {
    console.error(err);
    send(res, 500, { error: String((err as Error).message ?? err) });
  }
});

initLive().catch((err) => {
  console.error("LIVE init gagal (lanjut mode demo):", String(err?.message ?? err));
  console.error("Periksa T3N_API_KEY dan jalankan ulang server.");
});

server.listen(PORT, () => {
  console.log(`Agen Tagihan Pribadi jalan di http://localhost:${PORT} (mode: ${LIVE ? "live" : "demo"})`);
});
