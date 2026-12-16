import assert from "node:assert/strict";
import {api,path,worker,login,post,dispose} from "./worker-fixture.mjs";
try{
 const a=await login("Ana"),b=await login("Bob");
 const room=async (name,secret=false)=>(await post(path+"/channels",{name,private:secret},a.token)).id;
 const main=await room("inboxtest"),hidden=await room("secretroom",true);
 const send=(body,parent_id,channel_id=main)=>a.ask("message",{type:"send",body,parent_id,channel_id,client_id:crypto.randomUUID()});
 const call=(endpoint,data,u=b)=>post(path+"/"+endpoint,data,u.token);
 const status=async(endpoint,data,u=b)=>(await worker.dispatchFetch(api+path+"/"+endpoint,{method:"POST",headers:{Authorization:"Bearer "+u.token,"Content-Type":"application/json"},body:JSON.stringify(data)})).status;

const data={source:"CGENERAL",name:"general",rows:[{ts:"1729000000.000101",body:"Ready",author:"Dave"},{ts:"1729000001.123456",parent:"1729000000.000101",body:"Yes",author:"Mary"}]};
assert.equal(await status("migration",data),403);
const {added,channel}=await call("migration",data,a);
assert.equal(added,2);
assert.equal((await call("migration",data,a)).added,0);
const [reply,root]=await call("library",{channel});
assert.equal(reply.parent_id,root.id);
assert.equal(reply.author,"Mary (Slack)");
assert.equal(reply.sent_at_ms,1729000001123);
assert.equal(await status("migration",{...data,source:"COTHER"},a),409);
assert.equal(await status("migration",{...data,source:"D12345"},a),400);
console.log("migration checks passed");
}finally{await dispose()}
