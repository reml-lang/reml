type vec3 = { x : float; y : float; z : float }

let dot a b = a.x *. b.x +. a.y *. b.y +. a.z *. b.z

let light = { x = -2.0 /. 3.0; y = 1.0 /. 3.0; z = 2.0 /. 3.0 }
let tones = ".:-=+*#%@"

let shade x y =
  let r2 = x *. x +. y *. y in
  if r2 > 1.0 then ' '
  else
    let normal = { x; y; z = sqrt (1.0 -. r2) } in
    let brightness = min 1.0 (max 0.0 (dot normal light)) in
    let last = float_of_int (String.length tones - 1) in
    tones.[int_of_float (brightness *. last +. 0.5)]

let () =
  for row = -10 to 10 do
    let y = -. (float_of_int row) /. 10.0 in
    let line = String.init 41 (fun col -> shade (float_of_int (col - 20) /. 20.0) y) in
    print_endline line
  done
