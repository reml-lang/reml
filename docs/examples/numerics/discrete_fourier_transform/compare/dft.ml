let dft samples =
  let size = Array.length samples in
  Array.init size (fun k ->
    let step = -2. *. Float.pi *. float_of_int k /. float_of_int size in
    let sum = ref Complex.zero in
    Array.iteri
      (fun n sample ->
        let phase = Complex.polar 1. (step *. float_of_int n) in
        sum := Complex.add !sum (Complex.mul sample phase))
      samples;
    !sum)

let () =
  let samples =
    Array.map (fun re -> { Complex.re = re; im = 0. }) [|1.; 2.; 3.; 4.|]
  in
  Array.iteri
    (fun k (value : Complex.t) ->
      Printf.printf "X[%d] = (%.6f, %.6f)\n" k value.re value.im)
    (dft samples)
