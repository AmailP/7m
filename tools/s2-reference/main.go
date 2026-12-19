// The reference values of the S2 tests (crates/m7-scene/tests/data/s2_reference.txt),
// from Google's S2 library for Go (github.com/golang/geo, version 70ef4d6e12e6 of
// 18 December 2026). In a scratch folder:
//
//   go mod init m7s2ref && go get github.com/golang/geo@70ef4d6e12e6
//   go run . > s2_reference.txt
//
// One line per point: latitude, longitude [deg], the bits of its unit vector as the
// library computes it (x, y, z), then level:token of the cell holding it at nine levels.
package main

import (
	"fmt"
	"math"

	"github.com/golang/geo/s2"
)

func main() {
	pts := [][2]float64{
		{45.885, 10.842}, {45.88366, 10.84436}, {45.9330, 10.8972}, {38.0083, 14.2524},
		{44.484, 10.842}, {44.4843, 10.842}, {44.4837, 10.842},
		{90, 0}, {-90, 0}, {89.9999, 123.4}, {-89.9999, -45.6},
		{0, 180}, {0, -180}, {12.5, 179.9999}, {-33.3, -179.9999},
		{0, 0}, {0, 45}, {0, -45}, {35.264389682754654, 45}, {-35.264389682754654, -135},
		{51.4779, -0.0015}, {40.7128, -74.006}, {-33.8688, 151.2093}, {64.1466, -21.9426},
	}
	seed := uint64(0x9E3779B97F4A7C15)
	next := func() float64 {
		seed = seed*6364136223846793005 + 1442695040888963407
		return float64(seed>>11) / float64(uint64(1)<<53)
	}
	for len(pts) < 200 {
		lat := math.Asin(2*next()-1) * 180 / math.Pi
		lon := 360*next() - 180
		pts = append(pts, [2]float64{lat, lon})
	}
	levels := []int{0, 1, 5, 9, 11, 13, 15, 22, 30}
	for _, ll := range pts {
		p := s2.PointFromLatLng(s2.LatLngFromDegrees(ll[0], ll[1]))
		leaf := s2.CellFromPoint(p).ID()
		fmt.Printf("%v %v %016x %016x %016x", ll[0], ll[1], math.Float64bits(p.X), math.Float64bits(p.Y), math.Float64bits(p.Z))
		for _, l := range levels {
			c := leaf.Parent(l)
			fmt.Printf(" %d:%s", l, c.ToToken())
		}
		fmt.Println()
	}
}
