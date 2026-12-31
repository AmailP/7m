# The gamepad's steering and pedals

Design note, 30 December 2026. The stick and the triggers of a gamepad go by what the car in hand can
do. One law each: a curve times an end.

## The aim

- Every steering angle the car can use is within the stick's reach, and the angles that matter can be held.
- The same movement of the thumb means about the same thing in every car.
- Every figure is one a player understands: a share, a speed, a time.

## Approaches

| | What it is | For | Against |
| --- | --- | --- | --- |
| By speed | The whole stick is a share of full lock that falls in a straight line with the speed | Plain; leaves the tyres to the driver | The same table for every car |
| By grip | The whole stick is the angle of the car's best cornering at its speed | The same feel in every car | Holds back who wants to go past the grip |
| By force | The stick pulls on the steering wheel | Feels the tyres | The wheel gets lighter past the best angle, so a held stick runs away |

Decided on 30 December 2026: by grip with the driving aids on, by speed with them off.

## The car's figures

The car gives three numbers (`Grip`), worked out in `car_grip.rs` from its weights, its tyres and its setup:

| Number | What it is |
| --- | --- |
| Best cornering | 0.98 of what the weaker axle holds in a steady bend on dry asphalt, with the load moved to the outer wheels |
| Slip | the front tyres' slip angle less the rear's at that cornering |
| Second lock | the share of the pedal at which a second wheel would lock now, from the load, the side force and the ground of each wheel; the axle a pulled handbrake holds is left out, and while the driver steers a wheel that carries less than 7 % of the car's weight |

## The stick

`x` is the stick after its dead zone (5 % of the travel).

    angle = end * x^p        p = ln(half) / ln(0.5), so that half the stick gives `half`

| | End | Half |
| --- | --- | --- |
| Aids on | wheelbase * best cornering / speed², plus the slip (at least 1°); at most full lock | 44 % |
| Aids off | full lock at a standstill, 35 % of it at the car's top speed (`top_speed_kmh` in its file), a straight line in between | 15 % |

Against a slide the end opens by the angle the tail is out, up to full lock. The driver
countersteers. The hands turn the steering wheel by half a turn in 0.23 s, out and back; that is the only
delay.

## The triggers

Each counts over its whole travel, and is one curve, as the stick's. Half the throttle's trigger gives 26 % of
its pedal, half the brake's 18 % of its end.

| Brake | End |
| --- | --- |
| Aids off | the whole pedal |
| Aids on | 93 % of the second lock; it eases off at once and follows a growing grip in 0.06 s |

Decided on 30 December 2026: with the aids one wheel may lock, two may not; in a bend a wheel under 7 % of the car's weight does not
count. It is the inner rear one. It locks at next to no pedal, and while it counted it kept the other three from braking.

Whether the car is in a bend goes by the stick: a car that brakes straight can pull aside by itself (il Camoscio with 0.45 g),
so its own forces do not tell the two apart. A straight stop stays as it was. When fewer than two wheels would be left to count,
over a crest or with the handbrake pulled, the hanging ones count too.

A finger on the touch screen goes the same way, without the dead zone and with an even throttle.

## The page

Decided on 30 December 2026: the drawer's Controller tab shows the gamepad's page while a gamepad is chosen. It has the aids'
switch, a reset and thirteen values in four blocks, each beside the plot of its law with a dot at the present travel or speed.

| Block | Values |
| --- | --- |
| Steering | starts at 5 %; curve 15 % with the aids off, 44 % with them on, the one in use shown |
| Limit steering at higher speeds, for the aids off | most 100 % up to 0 %, least 35 % from 100 % of the car's top speed |
| Throttle | starts at 0 %, curve 26 %, max 100 % |
| Brake | starts at 0 %, curve 18 %, max 100 % |

"Curve" is what half the travel gives. "Max" takes its share off the pedal the law gives, so it never raises what the aids allow.
The plots draw the driving laws themselves.

## The files

The law is `controls/shaping/gamepad.rs`, what it needs of the car `car_grip.rs`, the page `gamepad_page.rs`. The page's values are in
`assets/controls/controller.json`; the rest are constants of the law, with their basis.

The page's values were chosen by driving, not derived: la Scheggia for eight minutes on the road from Tusa to Milianni, up to 175 km/h,
on 30 December 2026. The stick keeps a start of 5 %: at rest it stood up to 4.5 % off the middle in that drive's recording, and with the aids on
3.3 % would take the car about 0.7 m off a straight line in two seconds at 100 km/h (worked out from the law).

Decided on 30 December 2026: one plain curve for each plot; what an older game saved for the gamepad is not read.

## Checks

- Every car in the folder is driven by stick and triggers: one locked wheel at most with the aids in a straight stop, on dry, wet and loose ground;
  in a bend a second one only while the lighter of the two carries under 7 %; the whole stick corners at 85 % of the best or more, in la Berta and la Gipippa while the tail slides (`pad_drive_tests.rs`).
- Rolling backwards the steering opens on the side against the slide, and one wheel at most locks with the aids.
- The keyboard's and the wheel's records stay the same to the bit.

## Known limit

Measured on 30 December 2026 in la Scheggia: the whole stick for 0.3 s, then let go, driving aids on. The yaw rate swings back by up
to 33 % of the first swing at 200 km/h (20 % in the game before), and dies out; up to 170 km/h by less than 25 %.

## Assumed

0.98 of the axle's cornering; 7 % of the weight, about what the inner rear wheel carries at most as it locks in a bend; a wheel counts as locked beyond a slip of -0.25; 93 %, 0.06 s and 1° were chosen by driving and by
the scripted stops; the brake with aids never goes below 3 % of the pedal.

## Non-goals

The car's physics; the keyboard's and the wheel's feel; bindings of a gamepad's buttons.
