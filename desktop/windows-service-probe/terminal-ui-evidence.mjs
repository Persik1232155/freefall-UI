export function terminalUiEvidence(snapshot,outcome){
 if(!['stopped','error'].includes(outcome))throw Error('Unexpected terminal projection');
 const bounds=snapshot?.bounds,dpi=snapshot?.dpi,controls=snapshot?.controls;
 if(!Array.isArray(bounds)||bounds.length!==4||!bounds.every(Number.isFinite)||bounds[2]<500||bounds[3]<300||!Number.isInteger(dpi)||dpi<48||dpi>384||!Array.isArray(controls))return {ok:false,reason:'invalid-native-window-geometry'};
 const [x,y,w,h]=bounds,scale=dpi/96,bottom=y+h,band=Math.ceil(32*scale)+4,footerLeftLimit=x+Math.min(w,Math.ceil(256*scale));
 const inside=b=>Array.isArray(b)&&b.length===4&&b.every(Number.isFinite)&&b[2]>0&&b[3]>0&&b[0]>=x-2&&b[1]>=y-2&&b[0]+b[2]<=x+w+2&&b[1]+b[3]<=bottom+2;
 const footerBox=b=>inside(b)&&b[1]>=bottom-band&&b[0]<footerLeftLimit&&b[0]+b[2]<=footerLeftLimit;
 const idle=name=>typeof name==='string'&&name.length<=32&&name.startsWith('Engine available')&&name.endsWith('idle');
 const expected=outcome==='stopped'?'Stopped':'Error';
 const badges=controls.filter(v=>v.Type==='StatusBar'&&v.Name===expected&&inside(v.Bounds)&&v.Bounds[1]+v.Bounds[3]<=bottom-band);
 const footer=controls.filter(v=>v.Type==='Text'&&footerBox(v.Bounds)&&(outcome==='stopped'?v.Name==='Stopped':idle(v.Name)));
 const opposite=controls.some(v=>v.Type==='StatusBar'&&v.Name===(outcome==='stopped'?'Error':'Stopped'))||outcome==='error'&&controls.some(v=>v.Type==='Text'&&v.Name==='Stopped'&&footerBox(v.Bounds));
 const stopVisible=controls.some(v=>v.Id==='stop-task'&&v.Enabled),modalVisible=controls.some(v=>v.Id==='dialog-title'&&v.Type==='Text');
 return {ok:badges.length===1&&footer.length===1&&!opposite&&!stopVisible&&!modalVisible,dpi,rootBounds:bounds,footerBand:band,badgeCount:badges.length,footerCount:footer.length,badgeBounds:badges.length===1?badges[0].Bounds:null,footerBounds:footer.length===1?footer[0].Bounds:null,badgeType:badges.length===1?badges[0].Type:null,footerType:footer.length===1?footer[0].Type:null,footerKind:footer.length===1?(outcome==='stopped'?'stopped':'idle'):null,opposite,stopVisible,modalVisible};
}
