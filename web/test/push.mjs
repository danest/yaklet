import assert from "node:assert/strict";
process.env.YAKLET_TEST_PUSH="1";
const {api,path,worker,login,post,dispose,pushes}=await import("./worker-fixture.mjs");
try{
 const a=await login("Ana"),b=await login("Bob");
 const room=async (name,secret=false)=>(await post(path+"/channels",{name,private:secret},a.token)).id;
 const main=await room("inboxtest"),hidden=await room("secretroom",true);
 const send=(body,parent_id,channel_id=main)=>a.ask("message",{type:"send",body,parent_id,channel_id,client_id:crypto.randomUUID()});
 const call=(endpoint,data,u=b)=>post(path+"/"+endpoint,data,u.token);
 const status=async(endpoint,data,u=b)=>(await worker.dispatchFetch(api+path+"/"+endpoint,{method:"POST",headers:{Authorization:"Bearer "+u.token,"Content-Type":"application/json"},body:JSON.stringify(data)})).status;

const url="https://fcm.googleapis.com/fcm/send/",register=(id,extra={})=>call("push",{action:"add",endpoint:url+id,...extra});
assert.equal(await status("push",{action:"add",endpoint:"https://example.com/x"}),400);
await register("working");await register("expired");await register("removed");
await call("push",{action:"remove",endpoint:url+"removed"});
let minutes=Math.floor(Date.now()/60000)%1440;
await register("quiet",{quiet_start:(minutes+1430)%1440,quiet_end:(minutes+10)%1440});
await send("@Bob follow up");
await send("Regular chat");
await send("@Bob secret",undefined,hidden);
for(let i=0;i<24&&pushes.length<2;i++)await new Promise(r=>setTimeout(r,500));
assert.deepEqual(pushes.sort(),[url+"expired",url+"working"]);
assert.equal((await call("push",{action:"status",endpoint:url+"expired"})).active,false);

console.log("push checks passed");
}finally{await dispose()}
