//! How far lattices stray from the true curve, how sharply triangles turn, and how big they get.
use lattice_generator::{mesher::{self, Solid, cross, dot, sub}, plan, shape::Found, sheet::Floor}; use serde_json::json; use std::collections::HashMap;
fn main(){
 let f=|solid|Found{solid,floor:[Some(Floor{thick:2.,radius:50.}),None],origin:[0.;3],axes:[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]};
 for (n,found,cell,wall) in [("mark",f(Solid::Pipe{r_in:48.,r_out:50.,height:48.}),13.,1.5),("zz",Found{floor:[None;2],..f(Solid::Pipe{r_in:52.,r_out:60.,height:150.})},18.,1.5)] { if n=="zz"{continue}
 for pid in ["diamond","gyroid"] { for (grid,stray) in [(1.,9.),(1.,0.01),(0.85,0.01),(0.75,0.01),(0.65,0.01),(0.65,0.005)] {
  let Ok(p)=plan::params(&found,&json!({"pattern":pid,"cell":cell,"wall":wall,"top":false})) else{continue};
  let t0=std::time::Instant::now();
  let Ok((_,m))=plan::build(&mesher::Params{detail:p.detail*grid,stray,..p.clone()}) else{println!("{n} {pid} refused");continue};
  let el=t0.elapsed();
  let mut e:HashMap<(u32,u32),usize>=HashMap::new();for(i,t)in m.tris.iter().enumerate(){for k in 0..3{e.insert((t[k],t[(k+1)%3]),i);}}
  let nn:Vec<_>=m.tris.iter().map(|t|{let [a,b,c]=t.map(|i|m.points[i as usize]);let n=cross(sub(b,a),sub(c,a));let l=dot(n,n).sqrt();n.map(|x|x/l.max(1e-30))}).collect();
  let mut turn:Vec<f64>=Vec::new();let mut open=0;for(&(a,b),&i)in &e{match e.get(&(b,a)){None=>open+=1,Some(&j)=>if a<b{let x=dot(nn[i],nn[j]).clamp(-1.,1.).acos().to_degrees();if x>1.&&x<45.{turn.push(x)}}}}
  turn.sort_by(f64::total_cmp);let q=|k:f64|turn[((turn.len()-1) as f64*k) as usize];
  println!("{n} {pid:9} grid {:.2} stray {stray}: {:.2}M tris {:>3.0} MB, left {:.3}, turns median {:.1} 95% {:.1} 99% {:.1}, pieces {} open {open} {el:?}",p.detail*grid,m.tris.len() as f64/1e6,m.tris.len() as f64*5e-5,m.stray,q(0.5),q(0.95),q(0.99),m.pieces);
 }}}}
