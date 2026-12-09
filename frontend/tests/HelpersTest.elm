module HelpersTest exposing (dispatchSuite, phaseSuite, suite)

import Expect
import Helpers exposing (dispatchNotice, phaseLabel, plural, poolCount, poolLabel)
import Test exposing (Test, describe, test)


suite : Test
suite =
    describe "Helpers"
        [ describe "poolLabel"
            [ test "first pool is A" <|
                \_ -> poolLabel 0 |> Expect.equal "A"
            , test "26th pool is Z" <|
                \_ -> poolLabel 25 |> Expect.equal "Z"
            , test "27th pool goes on with AA" <|
                \_ -> poolLabel 26 |> Expect.equal "AA"
            , test "AZ is followed by BA" <|
                \_ -> poolLabel 52 |> Expect.equal "BA"
            , test "ZZ is followed by AAA" <|
                \_ -> List.map poolLabel [ 701, 702 ] |> Expect.equal [ "ZZ", "AAA" ]
            ]
        , describe "plural"
            [ test "zero takes the singular" <|
                \_ -> plural 0 "équipe" "équipes" |> Expect.equal "0 équipe"
            , test "one takes the singular" <|
                \_ -> plural 1 "équipe" "équipes" |> Expect.equal "1 équipe"
            , test "two take the plural" <|
                \_ -> plural 2 "équipe" "équipes" |> Expect.equal "2 équipes"
            ]
        , describe "poolCount"
            [ test "half the teams is the most pools allowed" <|
                \_ -> poolCount 10 "5" |> Expect.equal (Ok 5)
            , test "more pools than half the teams is refused" <|
                \_ -> poolCount 10 "6" |> Expect.equal (Err "5 poules max pour 10 équipes")
            , test "three teams allow a single pool" <|
                \_ -> poolCount 3 "2" |> Expect.equal (Err "1 poule max pour 3 équipes")
            , test "zero pools is refused" <|
                \_ -> poolCount 10 "0" |> Expect.equal (Err "au moins 1 poule")
            , test "a non-number is refused" <|
                \_ -> poolCount 10 "x" |> Expect.equal (Err "nombre de poules invalide")
            , test "surrounding spaces are ignored" <|
                \_ -> poolCount 10 " 2 " |> Expect.equal (Ok 2)
            ]
        ]


dispatchSuite : Test
dispatchSuite =
    let
        court name current =
            { court = name, current = current, next = Nothing, previews = [] }

        board courts =
            { courts = courts, matches = [] }
    in
    describe "dispatchNotice"
        [ test "says nothing when a match started" <|
            \_ ->
                dispatchNotice (board [ court "c1" Nothing ]) { started = [ "m1" ], resting = 0 }
                    |> Expect.equal Nothing
        , test "explains matches held back for rest" <|
            \_ ->
                dispatchNotice (board [ court "c1" Nothing ]) { started = [], resting = 2 }
                    |> Expect.equal (Just "2 matchs prêts en attente : équipes au repos")
        , test "explains that every court is busy" <|
            \_ ->
                dispatchNotice (board [ court "c1" (Just "m1") ]) { started = [], resting = 0 }
                    |> Expect.equal (Just "Aucun terrain libre")
        , test "explains that nothing is ready on a free court" <|
            \_ ->
                dispatchNotice (board [ court "c1" Nothing ]) { started = [], resting = 0 }
                    |> Expect.equal (Just "Aucun match prêt")
        ]


phaseSuite : Test
phaseSuite =
    describe "phaseLabel"
        [ test "names the draft in French" <|
            \_ -> phaseLabel "Draft" |> Expect.equal "Préparation"
        , test "names the pool phase in French" <|
            \_ -> phaseLabel "PoolPhase" |> Expect.equal "Poules"
        , test "names the bracket phase in French" <|
            \_ -> phaseLabel "BracketPhase" |> Expect.equal "Phase finale"
        , test "names the finished tournament in French" <|
            \_ -> phaseLabel "Finished" |> Expect.equal "Terminé"
        , test "shows an unknown phase as is" <|
            \_ -> phaseLabel "Mystery" |> Expect.equal "Mystery"
        ]
