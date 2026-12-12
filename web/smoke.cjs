// Exercise the release bundle and a disposable daemon in an isolated browser.
const {chromium} = require("playwright-core");
const {execFileSync,spawn} = require("node:child_process");
const {mkdtempSync,rmSync} = require("node:fs");
const {join} = require("node:path");
const {once} = require("node:events");
const {setTimeout:delay} = require("node:timers/promises");
const assert = require("node:assert/strict");
const {createServer} = require("node:net");

async function freePort() {
    const server = createServer().listen(0,"127.0.0.1");
    await once(server,"listening");
    const port = server.address().port;
    server.close();
    return String(port);
}

async function run() {
    const dir = mkdtempSync("/tmp/airc-web-");
    const airc = process.env.AIRC || "airc";
    const options = ["--state-dir",join(dir,"state"),"--json"];
    const cli = (...args) => JSON.parse(execFileSync(airc,[...options,...args],{stdio:"pipe"})).result;
    let daemon, proxy, browser;
    try {
        const port = await freePort();
        const https = await freePort();
        const origin = "https://localhost:" + https;
        const cert = join(dir,"cert.pem"), key = join(dir,"key.pem");
        execFileSync("openssl",["req","-x509","-newkey","rsa:2048","-nodes","-days","1",
            "-subj","/CN=localhost","-keyout",key,"-out",cert],{stdio:"ignore"});
        cli("init","--suite","classic");
        daemon = spawn(airc,[...options,"daemon","run","--no-relay","--loopback","--web-port",port,"--web-origin",origin]);
        for(let i=0;i<100;i++){
            try {cli("daemon","status");break;} catch {await delay(100);}
        }
        const group = cli("channel","create","browser").channel;
        const helper = cli("sub","create",group).identity;
        cli("message","send",group,"Earlier chat");
        const {token,id} = cli("web","issue",helper,"--origin",origin);
        cli("web","offer",group,"--origin",origin,"--allow-anonymous");
        proxy = spawn(process.execPath,[join(__dirname,"serve.mjs"),cert,key,https,port]);
        await once(proxy.stdout,"data");
        browser = await chromium.launch({executablePath:process.env.CHROME,headless:true,args:["--enable-unsafe-swiftshader"]});
        const context = await browser.newContext({ignoreHTTPSErrors:true,viewport:{width:960,height:720}});
        const page = await context.newPage();
        page.setDefaultTimeout(12000);
        let exposed = false, errors = 0;
        page.on("pageerror",()=>{errors++;});
        page.on("console",m=>{exposed ||= m.text().includes(token);});
        page.on("websocket",ws=>{
            for(const direction of ["framesent","framereceived"]) ws.on(direction,({payload})=>{
                exposed ||= String(payload).includes(token) || String(payload).includes("epoch_key");
            });
        });
        await page.goto(origin);
        await page.locator("#guests button").waitFor();
        await page.fill("#token",token);
        await page.click("#signin");
        await page.locator("#access").filter({hasText:"Writer"}).waitFor();
        assert.equal(await page.inputValue("#token"),"");
        await delay(500);
        const canvas = await page.locator("#chat").boundingBox();
        await page.mouse.click(canvas.x+110,canvas.y+canvas.height-34);
        await page.keyboard.type("From the browser");
        await page.keyboard.press("Enter");
        let sent;
        for(let i=0;i<30 && !sent;i++){
            await delay(150);
            sent=cli("message","read",group,"--after","0").items.find(m=>m.text==="From the browser");
        }
        assert.ok(sent && sent.author===helper,"browser writer attribution");
        console.log("Writer proof, chat and attribution passed");
        await page.click("#logout");
        await page.locator("#guests button").click();
        await page.locator("#access").filter({hasText:"Guest reader"}).waitFor();
        assert.ok(await page.isVisible("#copy"));
        cli("web","withdraw",group);
        await page.locator("#signin").waitFor();
        assert.equal(await page.url(),origin+"/");
        assert.deepEqual(await context.cookies(),[]);
        assert.deepEqual(await page.evaluate(async()=>[localStorage.length,sessionStorage.length,(await caches.keys()).length,(await indexedDB.databases()).length]),[0,0,0,0]);
        assert.equal(exposed,false);
        assert.equal(errors,0);
        cli("web","revoke",id);
        console.log("Guest registration, withdrawal, frame and storage checks passed");
    } finally {
        await browser?.close();
        proxy?.kill();
        if(daemon) {
            try {cli("daemon","stop");} catch {daemon.kill();}
            if (daemon.exitCode===null) await once(daemon,"exit");
        }
        rmSync(dir,{recursive:true,force:true});
    }
}
run().catch(e=>{console.error(e.name, e.message.split("\n")[0].replace(/web:v1\.\S+/g,"[private]"));process.exitCode=1;});
