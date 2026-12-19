# Wildbound sign-in

Run this service separately from game servers. Use a dedicated PostgreSQL database with table creation rights and a trusted certificate for the sign-in origin. The native app accepts HTTPS only, with no path or trailing slash. The issuer comes from local configuration. A game server cannot select a new issuer for its clients.

```sh
npm ci
npm run build
export WILDBOUND_SIGNIN_ORIGIN=https://signin.example.org
export JOYID_NETWORK=testnet
export PGDATABASE=wildbound_signin
export TLS_CERT=/path/to/fullchain.pem
export TLS_KEY=/path/to/privatekey.pem
npm start
```

The server binds to 127.0.0.1 by default and uses the port in the origin. Use a local development certificate trusted by the browser and operating system, or a controlled TLS ingress. Configure the standard PostgreSQL environment variables for the service process only. Keep TLS keys, password files and database connection strings outside the checkout.

## Credential verification

The browser uses [JoyID CKB challenge signing](https://docs.joyid.dev/guide/ckb/sign-message). The server uses [SDK signature verification](https://docs.joyid.dev/guide/ckb/verify-message) from @joyid/ckb 1.1.4. The supported subset consists of WebAuthn ES256 primary and secondary keys. Reject session keys, unsupported algorithms and unverified bindings. Check the signed challenge, origin, relying party hash, user presence and verification. Decode the CKB address, compare the network and JoyID lock script, and retain the entire serialized script as the account identity.

For each sign-in, perform a separate current credential lookup using the network-specific JoyID credentials endpoint documented in the SDK's verifyCredential implementation. Require exact account and public key membership. Network errors, non-success responses or missing membership prevent admission. This trusts the JoyID registry. Actual provider responses for each key type and device recovery need end-to-end verification before release.

## Session handling

The desktop holds the verifier and listens on an ephemeral IPv4 loopback port. The browser delivers a single-use code and state to the fixed callback path. The exchange follows [PKCE S256](https://www.rfc-editor.org/rfc/rfc7636) and the [native loopback flow](https://www.rfc-editor.org/rfc/rfc8252). The optional naming grant is separate from the desktop session. Choosing a name can be deferred. Use Settings → Networking while signed in to bind a public name later. Reconnect to update the roster. A failed or conflicting name leaves the account playable.

The game server advertises a per-process UUID and a campaign identifier. Both are checked on ticket consumption. The issuer hashes codes, naming grants, sessions and tickets before storage. Session expiry is eight hours. Tickets expire after twenty seconds. A session can be revoked through POST /v1/revoke with its bearer token. The issuer checks revocation again when consuming a ticket. Admission never forwards a desktop session to the game server. Do not log request bodies, authorization headers, or callback URLs.

## Official worlds

Start the issuer to apply `schema.sql`. On a dedicated issuer and network, provision one service-owned backing record per world. Its administrator ID stays with the worker and cannot enter the world as a player. Use a dedicated service identity with no player credential. For example, in the issuer database, create a new world with an opaque internal account marker and a reachable game TCP endpoint. Replace the example HTTPS origin and endpoint with the configured values.

```sql
WITH operator_id AS (
    INSERT INTO wb_player(network,account_lock)
    VALUES ('testnet',uuid_send(gen_random_uuid())) RETURNING id
), backing AS (
    INSERT INTO wb_home(administrator) SELECT id FROM operator_id RETURNING campaign
)
INSERT INTO wb_world(campaign,issuer,title,endpoint)
SELECT campaign,'https://signin.example.org','Orun','orun.example.org:24114' FROM backing
RETURNING campaign;
```

Pin the [worker](#home-worker) to the returned campaign using `WILDBOUND_HOME_SLOT`. Route its game port to the advertised endpoint. Keep the storage volume attached across restarts. The worker listens on loopback. Listed worlds read `world_max_players` in `server/server_config/settings.ron` at startup. The default is 32, including for older files that omit it. Valid values are 1 through 128. Private rooms still read `max_players` (1 through 4). Size the deployment using a representative workload. The [connection test](../wildbound/Orun.md#concurrent-workshop-edits) covers only one part of a session. Resident registration is independent of this connection limit. There is no client-supplied address in this path.

After JoyID authentication, `POST /v1/worlds` lists published titles and IDs. `POST /v1/enter` takes a campaign, enrolls a resident once, and returns the shared lease and endpoint. A first visit gets an enrollment number under the world lock. The listener confirms the last number it has loaded. Until then, only the arriving player sees `starting`, and the issuer withholds tickets for that player. Existing residents can keep working. Revoking access still changes the roster that fences pending writes. The client waits for a joinable instance before requesting a single-use ticket. Existing private seats do not grant entry. Set `listed=false` during maintenance to stop new admissions. Keep the directory row in place. An issuer and network with no directory rows still supports the private development harness.

Start the issuer against an empty database. It creates the tables from `schema.sql`. The native listener confirms enrollment before admission. See [the generated account test](../wildbound/Orun.md#hosted-home-recovery) for the local run.

### Public workshop

An official server starts without public workshops. Register one row per site in the issuer database. Each site reserves an 11 × 11 footprint for the survey. Centres must differ by at least 11 cells on either horizontal axis, even at different levels. PostgreSQL enforces this on insertion and relocation. Replace the campaign placeholder with the ID from directory setup. This example opens an earthworks site.

```sql
INSERT INTO wb_workshop(campaign,east,south,level)
VALUES ('<campaign>',129,385,24);
```

Alternatively, on a fresh world, use the three timber surveys from the [cross-district trial](../server/src/orun/crossing/home/mill/caravan/pact/district.rs). This grants residents access to shared timber. Residents still need to build the benches and coppices, register each pair and sign the route.

```sql
INSERT INTO wb_workshop(campaign,east,south,level,timber) VALUES
    ('<campaign>',147,354,26,true),
    ('<campaign>',128,385,24,true),
    ('<campaign>',168,343,28,true);
```

Address a grant by its full key. For example, to pause timber at the first site alone, run the following command.

```sql
UPDATE wb_workshop SET timber=false
 WHERE campaign='<campaign>' AND (east,south,level)=(147,354,26);
```

Registered residents share soil, masonry, planting beds, cord, boards and salvage within the marked volume. Keep sensitive structures outside it. The grant includes [station orders and dispatch](../wildbound/Orun.md#public-workshop) on permitted facilities. It excludes manual stock reserves, crew grants, operator takeovers and independent saw withdrawals. Public crossing maintenance, the stop board, gallery excavation and descaling follow current residency independently of this workshop grant. A resident who pitches the first public flag commissions a world worker. The registry retains the service principal and the work receipt records the actual resident.

To let residents place or salvage decks and operate chopping blocks and joiner's benches, set `timber=true` on the workshop row. This gives them access to all unreserved logs in the world store, including the orchard log. It also permits residents to place, service, drain and pack the [common cistern](../wildbound/Orun.md#catch-rain-from-a-roof) when its entire base, bearing and approach fit the survey. This includes drawing the service can at Reed Pool. Moving the site or withdrawing timber rights stops new manual access. A roof already in place continues to collect rain. Existing sites start with this permission off. A resident can collect another resident's boards. Finish outstanding cuts before withdrawing timber access or have the operator collect them. Set `timber=false` to revoke the timber grant or delete the row to withdraw the whole site. The ledger rechecks enrollment, site and timber permission before each new production debit and each crew step. Restore the original survey to resume paused work. Terrain reservations, support and exit checks still apply.

### Settlement saws

[Resident parcels](../wildbound/Orun.md#survey-a-home-parcel) work on listed worlds even without a workshop. The dedicated server installs the land tables in its world database. The server also migrates private station orders, the due-time index, batch receipts and in-transit timber. Keep the public workshop clear of existing parcels and their perimeter. Its grant cannot override registered land.

Initialize the current issuer schema in a fresh database. Start a matching dedicated server and client on protocol 95. Each workshop update changes its grant ID. A withdrawal followed by a new grant cannot revive an old survey or harvest request.

At saws with commissioning, collection and contribution enabled together, the [local counter](../wildbound/Orun.md#settlement-saws) can exchange a private delivery against a surplus in the town bin. Disable contribution to withdraw these orders. Existing paid cuts retain their ownership. Public and private stocks are still separate from district import allowances.

Settlement IDs are scoped to a campaign. A transfer between bins preserves the lot and piece number. Packing holds the original lot against a single dispatch. An unload must match the open dispatch and the item in the current character's bag. A loose log or bundle gets its first lot on deposit. Neither operation consumes import allowance. A public deposit requires an open saw with contribution enabled. The character writer commits the bag, stock, shipment and command receipt in one transaction.


In a workshop with timber rights, a resident can [survey their own coppice and adjacent bench](../wildbound/Orun.md#survey-a-timber-plot) with chalk. No manual site or locker insert is needed. Registration assigns an address and a common bin. The first permitted personal harvest opens the keeper's locker with no common stock allowance. A harvest goes to a single destination and closes any outstanding private offer. The original roof, lane and water rules still govern the saw. Set `wb_workshop.timber=false` to pause harvesting on plots that originated there. Use the individual station grants below to stop new cuts.

An operator can also register a standalone saw. A registered saw is a separate facility grant on a listed world. The settlement number groups bins within that world. All its registered residents can use the town bin, even without construction rights. A personal bin is selected by the authenticated player's UUID. Neither registration nor a quota transfers materials. Only grant common log imports when the shared store can spare them.

After the server has installed the game schema, use `psql` on the same database. Set `campaign` to the directory ID and `town` to a positive integer. Find a built bench and set `x`, `y`, `z` to its **native** coordinates from this query. Avoid sites held by a crew or a tank footprint.

```sql
WITH latest AS (
  SELECT DISTINCT ON (x,y,z) x,y,z,tile FROM orun_work
  WHERE campaign=:'campaign' ORDER BY x,y,z,revision DESC
)
SELECT x,y,z FROM latest WHERE tile=15;

BEGIN;
INSERT INTO orun_mill_site(campaign,town,x,y,z,contribution)
VALUES (:'campaign',:town,:x,:y,:z,true);
INSERT INTO orun_mill_bin(campaign,town,allowance)
VALUES (:'campaign',:town,2) ON CONFLICT DO NOTHING;
COMMIT;
```

Repeat for another bench with the same town to share its bin, or a different town for a separate bin. Each station uses an address in `orun_settlement`. Check its existing town numbers before allocating a new one. Never provision a personal bin under an unrelated town. An outstanding workshop cycle must finish before registration takes effect. A registered station cannot be dismantled by a normal work command. Leave existing cuts in place when changing rights.

For a resident-run line, enable timber on each participating survey. Stewards can [connect their three plots in game](../wildbound/Orun.md#open-a-three-town-river-route). A grant change invalidates only that survey's pending offers. Active routes and paid work survive. The game records each signature against the steward's original site and a mill receipt. Empty stores start empty.

For an operator-managed route on an unassigned Spring Cut, choose the middle saw and one farm bench by site UUID. Set the psql variables `campaign`, `intake`, `farms`, `wheel` and `outfall`. The outfall marks the low grazing terrace that receives the wash. The three town numbers must differ. Each world has one wheel and one outfall. Collect the batch and finish outstanding freight before changing the route.

```sql
INSERT INTO orun_spring_route(campaign,intake,mill,farms,wheel,outfall)
SELECT campaign, :intake, town, :farms, site, :'outfall'::uuid
FROM orun_mill_site WHERE campaign=:'campaign' AND site=:'wheel'::uuid
RETURNING *;
```

For [road repairs](../wildbound/Orun.md#restore-a-pack-trail), allow public construction on the trail and stock the **middle** town with an extra public log. One repair can earn that log per interrupted cut. Sealed cargo and the paid saw batch remain separate. Registering a route creates no goods.

At the wheel, enable commissioning and collection to let the paying locker switch a stopped cut to [hand sawing](../wildbound/Orun.md#finish-a-stalled-cut-by-hand). The original operation owns the log, the meter target and the board pair. The new receipt records who detached the drive. The settlement clock keeps running without residents. A later change to the roof or feed lane affects only the remaining work.

The downstream town offers one available public log for productive descaling while a river batch still needs flow. The worker receives it in their locker at that town. There is no reward when the farm bin is empty.

For [emergency freight](../wildbound/Orun.md#send-a-pack-animal-upstream), enable commissioning, collection and contribution on the farm and intake benches. Both must be in the authored district, within 96 cells on each horizontal axis and 16 vertically. Keep a walkable lane to a face of each bench. An open shipment pins the route even after wheel work ends. Withdrawing a bench right before exchange sends the animal back with the original payment. After exchange it delivers the purchased boards. The farm's pack animal belongs to the settlement and uses no personal work grant.

For [routine wheel deliveries](../wildbound/Orun.md#bring-watermill-boards-to-the-farms), enable those same three rights at the watermill and the outfall. Keep the farm within the same carrying range of the wheel. Collection of a public river cut, including one finished by hand, records its reach and lot in `orun_spring_batch`. A routine purchase requires one log beyond the quoted payment. The source receives the real payment at pickup.

A farm purchase covers one pair across both routes. Enable the same rights on the farm saw for a private supplier. Both supply paths use the posted rate of one to three logs. No price grant adds material. In `orun_spring_sale`, `demand` identifies either the cut receipt or the purchase receipt of the pair fitted at Broken Arch. Freight and trail repair use the same key. Use a fresh schema. The bridge requires a timber workshop with a crew flag in range of the farm saw. [Replacing its boards](../wildbound/Orun.md#replace-the-farm-boards-at-broken-arch) keeps one log in the farm bin. The database clocks the ten-minute premium from a contribution or the first installation of the purchased pair.

To allow one personal import, set `player` to a permanent resident UUID. To grant two metered draws, set `unit` to the active tank's unit ID from `orun_tanks`. These two grants are optional and independent.

```sql
INSERT INTO orun_mill_bin(campaign,town,keeper,allowance)
SELECT campaign,:town,player,1 FROM wb_world_resident
WHERE campaign=:'campaign' AND player=:'player'::uuid
ON CONFLICT DO NOTHING;

UPDATE orun_mill_site SET outlet=:'unit'::uuid,draws=2,reserve=1,
    draw_until=now()+interval '1 hour'
WHERE campaign=:'campaign' AND x=:x AND y=:y AND z=:z;
```

The spillway must actually point to this sheltered bench. The wheel may spend at most one measure per cut and must leave the reserve in the tank. This example expires in one hour. A null `draw_until` has no time limit. Set `draws=0` to withdraw water or `commissioning=false` to stop imports and new cuts. Keep `collection=true` to deliver paid pairs. Set `contribution=false` to stop transfers back to common building stock. Change `allowance` on the specific bin to adjust future imports. Each grant update invalidates outstanding offers. These grants are independent of `wb_workshop.timber`. Revoke both when closing a yard.

## Official character store

Official worlds start with an empty PostgreSQL register. They never read a local save. The home instance and generation fence both persistence workers. The updater and pre-admission recovery share a single fenced writer connection. Ordinary reads use the loader connection. Pending Spring Cut grants import on that writer before the keeper enters play. The same transaction saves the General skill group and acknowledges the grant. Each barter commits both equipment and bag trees before either participant receives confirmation. The registration receipt survives retirement. The Stable and Freeport own separate records.

## Home worker

Run the control service first to install the home and membership tables. The operator worker connects to the same PostgreSQL database as the issuer. Keep that database separate from local Orun saves and keep its connection details on the operator machine. The operator needs the built game checkout, Node dependencies and a persistent home directory. The example uses a local PostgreSQL socket with peer authentication.

```sh
export WILDBOUND_HOME_DATABASE='postgresql:///wildbound_signin?host=%2Fvar%2Frun%2Fpostgresql'
export WILDBOUND_HOME_ROOT="$HOME/.local/share/wildbound/homes"
export WILDBOUND_SIGNIN_ORIGIN=https://signin.example.org
node signin/worker.js
```

Run this command at the checkout root. The launcher polls for pending wakes, reserves one request and starts a native process. One slot serves one home at a time. Set `WILDBOUND_HOME_SLOT` to a specific campaign to pin that slot. The sample listens on loopback TCP 24114 with local server metrics on 24115. Keep the simulation files on durable storage. The official character register and native bag contents live in PostgreSQL. The launcher creates the campaign directory and first-run settings there. This checkout has no public address broker or cross-machine migration for those files.

A pinned launcher starts its listed world even without a wake. The foreground process keeps renewing and running when the last resident leaves. On restart an idle or expired lease admits one new generation. An existing wake keeps its original deadline. Unpinned launchers only pick up pending foreground requests. Keep one dedicated slot for each published world. Unlist before stopping the launcher for maintenance.

In the private harness the desktop calls `/v1/home`, `/v1/member` and `/v1/wake` with its JoyID session. The administrator has one home and three additional seats. A resident can wake the home and keep it active. A visitor can join during active play. The issuer checks membership on ticket creation and consumption and binds the ticket to the home, reserved instance and generation. The native login provider checks the returned generation. A membership change invalidates outstanding writes using the old roster. The room refreshes the roster on its next heartbeat.

A wake reserves up to two minutes for startup. In the private harness an empty ready listener waits up to 90 seconds for a member. Neither wait starts a new [production allowance](../wildbound/Orun.md#while-the-room-is-empty). The native worker renews its six-second lease on each heartbeat. Once the last eligible member leaves, a 90-second grace period allows a return to the current instance. After expiry the worker drains, saves its cursor and releases the lease. A replacement uses a new generation. The previous connection cannot spend, renew or close that generation.

## Hosted stable

The desktop calls `/v1/stable`, `/v1/move` and `/v1/cancel` through the same authenticated service. See [player commands](../README.md#move-a-companion-between-hosted-homes). Requests carry the current assignment generation as a decimal string. Only the issuer-managed ledger can register a capture or birth. The first open of an older hosted home checks the original events before registering its occupants. Keep the issuer and all hosted tables together when backing up the database.

The worker can settle a ticket while serving another home. An idle world takes a short reservation and runs the native ledger without a game listener. A resident wake can replace this reservation. A live world processes one request on each heartbeat. Pinning a worker limits both roles to that campaign. Both ends must have worker coverage.

The source settles its movement cursor, ends the assignment and records its departure revision with the ticket. A revoked invitation or an occupied destination slot sends the animal to the stable. The destination locks the same ticket as cancellation, checks the travelling generation and records arrival in the same transaction as the new home state. A process interruption leaves either the original request or the committed result for the next worker.

## Private Orun saves

The embedded server creates a startup UUID. After the user selects Continue with JoyID, the desktop requests a ticket for that UUID and a campaign identifier derived from the permanent player ID. The server consumes the ticket and checks the returned owner against that campaign before opening the save. The display name plays no part in selecting a save.

The running server advertises a different UUID. Its in-process client requests a fresh ticket for this second scope using the same authenticated session. The normal registration path consumes it. An expired or revoked session requires starting sign-in again. Cancelling during the browser handoff drops the callback listener and leaves the save unopened.

## Test boundary

Run the PostgreSQL tests against a disposable database whose name begins with wildbound_test. They use generated signing keys, the actual pinned signature verifier and a local membership fixture. The HTTPS service never installs a test registry. No external account, transaction or wallet balance is needed to run the tests. These tests do not establish successful sign-in on a real JoyID device.

## Wildbound testnet deployment

[The public site](https://wildbound.utxoplay.io/) explains how to start a desktop sign-in. Its [readiness endpoint](https://wildbound.utxoplay.io/healthz) reports the selected network after a database query. It does not exercise JoyID approval.

The [systemd unit](deploy/wildbound-signin.service) runs Node.js 24 under the unprivileged wildbound account. Install the Node binary at `/opt/wildbound/bin/node`. The dedicated PostgreSQL 16 cluster named wildbound uses peer authentication on the local Unix socket, port 55432, with TCP disabled. The wildbound login role owns only wildbound_signin. Keep game saves in a separate database. The service discards expired requests, authorization codes, tickets and sessions every 15 minutes. Player records survive cleanup.

Build the service with the locked npm install and browser build above. Publish the runtime dependencies, package metadata, index.html, signin.html, signin.css, dist/signin.js, identity.js, home.js, stable.js, service.js, server.js and schema.sql in a new root-owned release directory. Point `/opt/wildbound/current` at that directory. Restart only wildbound-signin when switching releases. Keep the previous release for rollback.

Use the HTTP challenge location in [the Nginx site](deploy/wildbound.conf) to provision the certificate by webroot before enabling the HTTPS block. Check the configuration with `nginx -t` before a graceful reload and after renewal. Nginx handles TLS and sends the original host over a private Unix socket. With `WILDBOUND_SIGNIN_SOCKET` set to an absolute path, the application opens no TCP listener. Keep access logging off for the sign-in site, including any outer proxy.

## Testnet asset approval

Build both browser entry points with `npm run build`. For a private testnet issuer only, `WILDBOUND_SPORE_APPROVALS=1` enables `/approve` and the two POST methods `review` and `approve`. Leave it unset for normal play. The switch rejects a mainnet configuration. Keep the same HTTPS origin and database as the internal operator. The page reads an opaque request from the URL fragment and immediately removes it from the address bar. It receives no desktop bearer, signing key or transaction builder.

The internal [pair registry](spore/registry.js) derives a request from a resolved proposal and a live session. Only the matching JoyID account can review and sign. The issuer checks the current credential membership and the account lock again. A sign-in proof cannot approve an operation. Each approval is bound to the request nonce, issuer, session, player, asset, assignment generation, revision and exact transaction terms. It expires after three minutes or when the session or assignment ceases to be current. A one-step transaction consumes its approvals when stored. Matched Freeport orders persist each participant's reply separately.

The [private Freeport service](spore/freeport.js) uses the same challenge flow for a signed listing, buyer reservation and cancellation. Each action requires both a test account approval and a signature by the relevant development wallet. Its tables are installed only by the disposable [two-home exercise](../wildbound/spore/README.md#freeport-order-and-receipt). Only the operator can supply live chain observations, pin funding or resume a pending transaction.

The private testnet issuer can expose a read-only journal with `WILDBOUND_FREEPORT_JOURNAL=1`. Use the same operator schema with the current pair, step, listing and channel review tables. This option adds only `POST /v1/freeport`. The ordinary deployment leaves it off. A desktop bearer and a JSON body such as `{"view":"mine","after":null}` return up to six entries and a cursor. The `market` view shows available offers. The `mine` view includes private orders for the requesting player. Expired holds are swept using the same database clock and locks as the order book. The response excludes player IDs, payout locks, approval material, transaction bodies and private journals. Its asset IDs and settlement hashes are development data. It cannot grant custody or authorize a purchase.

To enable [desktop orders](spore/desktop.js) in the private devnet exercise, also set `WILDBOUND_SPORE_APPROVALS=1`, `WILDBOUND_FREEPORT_RPC=http://127.0.0.1:PORT` and `REPLAY` to the absolute path of the growth verifier. Keep the RPC local. Use the current disposable schema including [wallet choices](spore/wallet.sql) and the local CKB indexer. The action-enabled journal accepts `{"view":"mine","id":"…","pick":true}` for a single matched order. Only the requesting account sees its own candidate outpoints and capacities. The issuer checks the development chain, genesis, canonical inclusions, transaction bodies, outputs and live data before requesting consent and again before committing. The stable view returns candidates, with an asset cursor and assignment generation. Order requests cannot supply a chain observation, payout address, price, transaction or verifier.

| POST under `/v1/` | Authority and result |
| --- | --- |
| `portrequest` | The desktop sends the selected asset and channel public key. Listing uses the assignment generation. Reservation and cancellation use the listing ID, version and expiry. The issuer chooses the deadlines and returns an opaque approval handle. |
| `portstatus` | Only the initiating desktop session can poll. A pending request contains no signing message. After JoyID approval, the signing desktop receives the canonical order terms including the participant IDs bound to the receipt. |
| `portdecline` | The browser can dismiss an unsigned order or channel review with its handle and matching testnet address. It cannot cancel a listing or invalidate a signed approval. |
| `portaccept` | The desktop submits the handle and independent channel signature. The issuer reconstructs terms, rechecks custody and commits one order action. The same session can recover its receipt digest after a lost response. |
| `portchoose` | Send the listing `id`, `version`, hold digest `match`, `phase` and `deposit` and `fee` choices. Each choice contains a CKB outpoint in `point` and decimal shannons in `capacity`. During `pledge` the buyer sends a null fee. During `close` only the buyer chooses and the deposit is null. The issuer rechecks each plain live source and locks the selection to this reservation. |
| `channelrequest` | The desktop sends the listing `id`, `phase`, `digest` and channel public key `wallet` from a matched order. The issuer verifies the participant, pinned proposal and live inputs. A fresh request supersedes that player's previous prompt for this phase. |
| `channelstatus` | The initiating session polls with `request`. The issuer returns a waiting status, the JoyID-approved funding or sale message, or a receipt for this player's recorded reply. |
| `channelaccept` | The desktop submits `request` and `signature` for a funding record or sale. A sale also requires a list of `endorsements` in Morph publication order, followed by the closing signature for cooperative settlement. The issuer checks every signature and the live cells before storing a reply. Retries must match the original response. The deposit and cooperative fee phases accept JoyID input witnesses through the browser only. |
| `channelarchive` | The original seller or buyer sends the listing `id` after both replies commit. Retain the message and both signed replies privately. Verify against the independent approval digest using [offline recovery](../wildbound/spore/README.md#personal-channel-archive). |

A version change invalidates outstanding prompts for that asset. A reservation never signs a funding transaction. The operator pins the proposal, drafts the growth history from the hosted ledger, handles chain submission and confirms delivery. [Home receipts](spore/work.js) bind the individual, keeper, campaign, edit revisions, delivery count and water supplied. The public order carries one to seven commitments. Only the private archive includes the source rows. Each development participant signs the same history independently. The browser cannot report a completed job. The normal deployment exposes none of these order or channel methods.

The [paid channel exercise](../wildbound/spore/README.md#paid-handover-between-two-homes) also supports consent to a signed Morph agreement. The [review service](spore/channel.js) consumes each approval when it records that participant's reply. The first participant can then sign out. The second verified reply advances a bilateral phase in the same database transaction. A cooperative closing fee uses a separate buyer-only request for the selected input. The accepted status acknowledges an individual reply. It conveys no right to dispatch the animal. The operator can later accept the exact signed allocation after the buyer resolves a dispute. Only verified canonical delivery changes the stable principal. A later RNA rest needs the buyer's approval alone.

The [private operator](../wildbound/spore/README.md#private-freeport-operator) runs separately from the HTTP issuer. It accepts local commands for one signed reservation and follows the registry's signed transactions in PostgreSQL. The desktop and worker share [development node checks](spore/devnet.js). The worker has no HTTP endpoints. An accepted command can precede chain delivery. Use the stable assignment and confirmed receipt for dispatch.

The browser signs game intents with `signChallenge`. The [JoyID development chain](../wildbound/spore/README.md#joyid-cell-locks) adds a separate `signRawTransaction` request for a resolved transaction. Only the private operator may create it. The page identifies a spend before signing and returns just the first witness for the connected account's input group. The issuer recomputes the group challenge, checks the main key against the account and membership registry, verifies the signature and preserves both type fields. For a matched order the issuer saves each witness on approval and rechecks both groups during assembly. A wallet signature may remain usable after the review expires. A message proof cannot satisfy a transaction request.

The native registry exercise uses fixed public P-256 test keys with a local membership fixture. The other exercises retain secp256k1 fixture locks. No public endpoint accepts transaction proposals or broadcasts transactions. A real wallet popup, subkey spending, testnet deployment and production assets remain outside the exercise.
