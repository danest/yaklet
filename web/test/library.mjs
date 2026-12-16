import assert from "node:assert/strict";
import {api,path,worker,login,post,dispose} from "./worker-fixture.mjs";
try{
 const a=await login("Ana"),b=await login("Bob");
 const room=async (name,secret=false)=>(await post(path+"/channels",{name,private:secret},a.token)).id;
 const main=await room("inboxtest"),hidden=await room("secretroom",true);
 const send=(body,parent_id,channel_id=main)=>a.ask("message",{type:"send",body,parent_id,channel_id,client_id:crypto.randomUUID()});
 const call=(endpoint,data,u=b)=>post(path+"/"+endpoint,data,u.token);
 const status=async(endpoint,data,u=b)=>(await worker.dispatchFetch(api+path+"/"+endpoint,{method:"POST",headers:{Authorization:"Bearer "+u.token,"Content-Type":"application/json"},body:JSON.stringify(data)})).status;

const file=await post(path+"/files?channel_id="+main+"&name=receipt.json",{amount:700},a.token);
const m=await a.ask("message",{type:"send",body:"Invoice",file_ids:[file.id],channel_id:main,client_id:"file"});
await a.ask("pinned",{type:"pin",channel_id:main,message_id:m.id,pinned:true});
await send("Invoice",undefined,hidden);
const search=data=>call("library",data);
assert.equal((await search({kind:"Files",term:"Receipt",author:"Ana",scope:"Pinned"}))[0].id,m.id);
for(const data of [{scope:"Saved"},{kind:"Images"},{channel:hidden},{author:"Bob"},{before:m.id},{end:m.sent_at_ms},{start:m.sent_at_ms+1}])assert.deepEqual(await search(data),[]);
assert.equal((await search({term:"Invoice",start:m.sent_at_ms})).length,1);

console.log("library checks passed");
}finally{await dispose()}
