import { useCallback, useEffect, useState } from "react";
import { desktopService } from "../services/desktop";
import { errorMessage, type Library } from "../services/library";
import type { StorageMeasurement } from "../services/models";
export function useStorage(library: Library | null) {
  const [sizes,setSizes]=useState<Record<string,StorageMeasurement>>({});
  const [busyId,setBusyId]=useState<string|null>(null); const [error,setError]=useState("");
  useEffect(()=>{if(!library)return;let active=true;desktopService.storage().then(values=>{if(active)setSizes(Object.fromEntries(values.map(value=>[value.gameId,value])));}).catch(e=>{if(active)setError(errorMessage(e));});return()=>{active=false;};},[library]);
  const measure=useCallback(async(id:string)=>{setBusyId(id);setError("");try{const value=await desktopService.measure(id);setSizes(old=>({...old,[id]:value}));}catch(e){setError(errorMessage(e));}finally{setBusyId(null);}},[]);
  const cancel=useCallback(()=>{void desktopService.cancelStorage().catch(e=>setError(errorMessage(e)));},[]);
  return{sizes,busyId,error,measure,cancel};
}
