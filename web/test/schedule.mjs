import assert from "node:assert/strict";
import {api,path,worker,login,post,dispose} from "./worker-fixture.mjs";
try{
 const a=await login("Ana"),b=await login("Bob");
 const room=async (name,secret=false)=>(await post(path+"/channels",{name,private:secret},a.token)).id;
 const main=await room("inboxtest"),hidden=await room("secretroom",true);
 const send=(body,parent_id,channel_id=main)=>a.ask("message",{type:"send",body,parent_id,channel_id,client_id:crypto.randomUUID()});
 const call=(endpoint,data,u=b)=>post(path+"/"+endpoint,data,u.token);
 const status=async(endpoint,data,u=b)=>(await worker.dispatchFetch(api+path+"/"+endpoint,{method:"POST",headers:{Authorization:"Bearer "+u.token,"Content-Type":"application/json"},body:JSON.stringify(data)})).status;

const root=await send("Follow up with support");
const later=(extra={})=>({action:"send",body:"Scheduled reply",target:root.id,token:crypto.randomUUID(),channel:main,due:Date.now()+1800,...extra});
const list=()=>call("schedule",{action:"list"});
assert.equal(await status("schedule",later({channel:hidden})),404);
assert.equal(await status("schedule",later({due:1})),400);
const cancel=later({body:"Never sent"}),job=later(),reminder=later({action:"remind",body:""});
for(const j of [cancel,job,job,reminder])await call("schedule",j);
assert.equal((await list()).length,3);
assert.deepEqual(await call("schedule",{action:"list"},a),[]);
await call("schedule",{action:"cancel",token:job.token},a);
await call("schedule",{action:"cancel",token:cancel.token});
for(let i=0;i<20&&(await list()).some(j=>j.state==="waiting");i++)await new Promise(r=>setTimeout(r,350));
assert.deepEqual((await list()).map(j=>j.state),["reminder"]);
assert.equal((await call("inbox",{action:"list",filter:"Unread"}))[0].id,root.id);
const history=await call("library",{channel:main});
assert.equal(history.length,2);
assert.equal(history[0].body,"Scheduled reply");
assert.equal(history[0].author,"Bob");
assert.equal(history[0].parent_id,root.id);
console.log("schedule checks passed");
}finally{await dispose()}
