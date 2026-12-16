import assert from "node:assert/strict";
import {api,path,worker,login,post,dispose} from "./worker-fixture.mjs";
try{
 const a=await login("Ana"),b=await login("Bob");
 const room=async (name,secret=false)=>(await post(path+"/channels",{name,private:secret},a.token)).id;
 const main=await room("inboxtest"),hidden=await room("secretroom",true);
 const send=(body,parent_id,channel_id=main)=>a.ask("message",{type:"send",body,parent_id,channel_id,client_id:crypto.randomUUID()});
 const call=(endpoint,data,u=b)=>post(path+"/"+endpoint,data,u.token);
 const status=async(endpoint,data,u=b)=>(await worker.dispatchFetch(api+path+"/"+endpoint,{method:"POST",headers:{Authorization:"Bearer "+u.token,"Content-Type":"application/json"},body:JSON.stringify(data)})).status;

const {id:channel}=await call("dms",{user_id:b.hello.user_id},a);
const aid=crypto.randomUUID(),bid=crypto.randomUUID();
const data=(action,id,sdp)=>({channel,action,id,sdp});
assert.equal(await status("calls",{channel:main,action:"join",id:aid},a),403);
assert.equal(await status("calls",{channel:hidden,action:"join",id:bid}),404);
assert.equal((await call("calls",data("join",aid),a)).offerer,true);
assert.equal(await status("calls",data("join",bid),a),409);
assert.equal(await status("calls",data("sync",bid)),403);
assert.equal((await call("calls",data("join",bid))).offerer,false);
assert.equal(await status("calls",data("sync",aid)),403);
await call("calls",data("sync",aid,"v=0 offer"),a);
assert.equal((await call("calls",data("sync",bid,"v=0 answer"))).sdp,"v=0 offer");
assert.equal((await call("calls",data("sync",aid),a)).sdp,"v=0 answer");
await call("calls",data("leave",bid));
assert.equal(await status("calls",data("sync",aid),a),410);

console.log("calls checks passed");
}finally{await dispose()}
