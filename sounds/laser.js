// Laser shot: a saw wave whose pitch falls exponentially.
const pitch = env([[0, 2400], [0.35, 180]], { curve: "exp" })
const amp = env([[0, 0], [0.005, 1], [0.35, 0]])

const laser = osc({ shape: "saw", freq: pitch, duration: 0.35 })
  .filter({ type: "lowpass", freq: 6000, q: 0.9 })
  .gain(amp)
  .gain(0.7)

export default scene([at(0, laser)])
