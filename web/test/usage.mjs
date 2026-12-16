import assert from "node:assert/strict";
import {api,path,worker,login,post,dispose} from "./worker-fixture.mjs";
try{
 const a=await login("Ana"),b=await login("Bob");
 const room=async (name,secret=false)=>(await post(path+"/channels",{name,private:secret},a.token)).id;
 const main=await room("inboxtest"),hidden=await room("secretroom",true);
 const send=(body,parent_id,channel_id=main)=>a.ask("message",{type:"send",body,parent_id,channel_id,client_id:crypto.randomUUID()});
 const call=(endpoint,data,u=b)=>post(path+"/"+endpoint,data,u.token);
 const status=async(endpoint,data,u=b)=>(await worker.dispatchFetch(api+path+"/"+endpoint,{method:"POST",headers:{Authorization:"Bearer "+u.token,"Content-Type":"application/json"},body:JSON.stringify(data)})).status;

assert.equal(await status("usage",{}),403);
const stats=()=>call("usage",{},a);
const before=await stats();
await send("confidential",undefined,hidden);
const file=await post(path+"/files?channel_id="+main+"&name=order.json",{example:"text"},a.token);
await a.ask("message",{type:"send",body:"Receipt",channel_id:main,file_ids:[file.id],client_id:"usage"});
const after=await stats();
assert.equal(after.messages,before.messages+2);
assert.equal(after.attachments,before.attachments+1);
assert.equal(after.bytes,before.bytes+file.size);
assert.doesNotMatch(JSON.stringify(after),/confidential|order.json|Receipt/);
assert.ok(after.hosted);
console.log("usage checks passed");
}finally{await dispose()}
